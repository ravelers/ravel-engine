# Writing stories in Ravel Script

A Crux story is a plain-text file. You write prose, list the player's choices under it, and add a little logic where the story needs to remember something or roll the dice.

```
title: The Lantern
blurb: A short walk in the dark.

item lantern: Old Lantern
  Dented, but it still lights.

== porch
The night is moonless. A lantern hangs by the door.

* Take the lantern
  ~ give lantern
  It's warm from the last person who held it.
  -> path
* Go without it -> path

== path
~ if has lantern
  The lantern shows a narrow path through the trees.
~ else
  You can't see your own hands.

* (if has lantern) Follow the path -> END "Home Safe"
* Feel your way forward
  ~ test wits
    success: You find the path by the sound of the stream. -> END "Home Safe"
    fail: You walk in circles until dawn. -> END "Lost Till Morning"
```

## The header

Settings go at the top, before the first scene, one per line.

| Setting | Meaning |
| --- | --- |
| `title:` | The story's name. Required. |
| `author:` | Who wrote it. |
| `blurb:` | One or two sentences shown on the story's card. |
| `tags:` | Comma-separated, like `mystery, short, cozy`. |
| `proficiencies:` | Skills the player may pick, like `Stealth, Lockpicking, Medicine`. `skills:` works too. |
| `skill <name>:` | A line about one skill, shown under it on the character sheet, like `skill Xenolinguistics: Talking to anything that isn't from Earth.` Up to 90 characters, one line per skill, for as many skills as you like. |
| `picks:` | How many of those skills a character picks, from 0 to 6. Two if you leave it out. When it covers the whole list, every character knows every skill. |
| `font:` | The typeface the story is read in. `book` if you leave it out. See below. |
| `color:` | The box colour: `vermilion`, `mustard`, `teal`, `cobalt`, `plum` or `rose`. One is picked for you if you leave it out. `colour:` works too. |
| `page:` | What the story is printed on: `paper` (the default), `white`, `parchment`, or `night` for a dark page with light ink. |
| `cover:` | An emoji printed on the box lid, like `cover: 🏮`. |
| `note:` | A few words from you, shown on the story's page: a dedication, a content note, a thank-you. |
| `stats:` | Your names for the stats, like `stats: might = Hull, wits = Sensors`. See below. |
| `builds:` | Your names for the ready-made builds, like `builds: bruiser = Marine, sage = Engineer`. |
| `outcomes:` | Your words for roll results, like `outcomes: crit = Clean hit, fail = Miss`. |
| `start:` | The first scene. Defaults to the first scene in the file. |
| `id:` | A short web-safe name. Defaults to one made from the title. |

`font:` sets the story text, the choices and the blurb on the story's page:

| Font | Feels | Suits |
| --- | --- | --- |
| `book` | Traditional serif | Fantasy, historical fiction, literary adventures |
| `sans-serif` | Clean, neutral | Contemporary, comedy, drama, anything |
| `monospace` | Technical, utilitarian | Sci-fi, cyberpunk, puzzles, terminals |
| `typewriter` | Tactile, a little vintage | Mysteries, noir, diaries, espionage |
| `display` | Expressive serif | Drama, gothic settings, fairy tales |
| `handwritten` | Personal, informal | Letters, journals, intimate stories |

### Your own words

Every story shares six stats, five ready-made builds and four roll results. Rename any of them to fit your world; players see your names on the character sheet, on rolls and in choice hints.

```
stats: might = Hull, agility = Thrusters, wits = Sensors, nerve = Morale
builds: bruiser = Marine, sneak = Scout, sage = Engineer, charmer = Diplomat, wanderer = Pilot
outcomes: crit = Clean hit, success = Hit, partial = Graze, fail = Miss
```

The stats are `might`, `agility`, `endurance`, `wits`, `nerve` and `presence`; the builds are `bruiser`, `sneak`, `sage`, `charmer` and `wanderer`; the results are `crit`, `success`, `partial` and `fail`. Leave out any you're happy with. In the script itself you keep writing the usual names, as in `~ test might`.

An emoji at the start of an ending's title becomes its badge, on the ending card and in the list of endings: `-> END "🏆 Hero of the Ford"`.

In the editor, **Look** shows the cover, colour, page and font as swatches; picking one writes the setting for you.

Items are declared in the header too. The indented line under an item is its description, shown when the player looks at their inventory. An emoji before the name becomes the item's icon on the character sheet; in the editor, click an item's icon under **Things** to pick one.

```
item brass_key: 🗝️ Brass Key
  Small, cold, and stamped with a lighthouse.
```

## The editor

The script is the story; everything else in the editor helps you write it.

- **Add** buttons write a scene, choice, roll, condition, item or ending for you. Press Tab to jump between the parts to fill in.
- Suggestions appear as you type: scene names after `->`, items after `has` or `give`, skills after `knows` or `+`. Press Ctrl-Space to ask for them anywhere.
- **Scenes** lists every scene. Click one to fold the others away and work on it alone; **Show every scene** brings them back.
- **Map** draws every scene and the ways between them, and marks scenes nothing leads to.
- **Things** lists every item, skill and flag, and each line that gives, checks or changes it.
- **AI-assisted** adds the `ai-assisted` tag, so players can find or skip stories written with AI help.

AI tools and scripts can write stories too: make an API key at the bottom of **Write**, and send it as `Authorization: Bearer <key>` to `/api/check`, `/api/walk`, `/api/stories` and `/api/stories/<slug>/publish`.

## Scenes

A scene starts with `==` and a name made of letters, numbers, `_` and `-`. Everything under it is that scene until the next `==`.

Lines next to each other form one paragraph. A blank line starts a new paragraph. Lines starting with `//` are comments for you; players never see them.

## Choices

Choices come after a scene's text. Each starts with `*` at the very start of the line. The indented lines under a choice run when the player picks it: they can show text, change things, roll dice, and move to another scene.

```
* Knock on the door
  Nobody answers, but the door swings open.
  -> hallway
* Walk away -> END
```

`-> hallway` at the end of a choice line, or at the end of any line of text, is a shortcut for putting it on its own line underneath. `=> map` and `<-` work the same way.

If a choice doesn't move anywhere, the player sees the text it printed and the same scene's choices again. That's handy for asking questions or looking around.

**Conditions.** Put `(if ...)` right after the `*` to show a choice only when something is true:

```
* (if has brass_key) Unlock the cellar -> cellar
* (if wits >= 13) Notice the scratches on the floor
```

**Tags.** Square brackets after the `*` change how a choice behaves:

- `[once]` disappears after the player has picked it once.
- `[show]` stays visible when its condition fails, greyed out with a hint such as "Needs Wits 13". Use it to show players what a different character could have done.

```
* [once] Ask about the lighthouse
* [show] (if might >= 14) Force the door open -> cellar
```

**Choices in every scene.** A section called `== *` holds choices offered everywhere, like a way to give up:

```
== *
* Give up and go home -> END "Home Again"
```

## Moving between scenes

| Line | Effect |
| --- | --- |
| `-> name` | Go to scene `name`. |
| `-> again` | Show the current scene again from the top. |
| `-> END` | End the story. |
| `-> END "The Lighthouse Keeper"` | End the story with a named ending. Players collect named endings, so give the good ones names. |
| `=> name` | Visit scene `name` as a side trip. |
| `<-` | Come back from a side trip to the scene you came from (its text shows again). |

Side trips suit maps, inventories and conversations you can step out of. Coming back runs the scene you return to from the top, text, `~` lines and all, and counts as another visit, so `~ if visits(hall) == 1` is true only on the first arrival. Keep one-time effects in choices, or behind a check like that.

A scene's own text can contain `->` too, which moves on as soon as the scene is entered; that's how you build a scene that only routes the player somewhere based on a condition.

## Remembering things

Lines starting with `~` change the story's state.

| Line | Effect |
| --- | --- |
| `~ give lantern` / `~ give 10 gold` | Add items. |
| `~ take lantern` / `~ take 3 gold` | Remove items (never below zero). |
| `~ set met_keeper` | Set a flag to true. |
| `~ set mood = "angry"` / `~ set trust = 3` | Set text or a number. |
| `~ set trust += 1` / `~ set trust -= 2` | Change a number. |
| `~ unset met_keeper` | Forget a flag or value. |
| `~ stat nerve -2` | Change a stat for the rest of the story. |
| `~ stat wits +2 for 3 turns` | Change a stat for the next three choices. |

Names that were never set count as false, 0 or empty text.

## Conditions

Conditions appear in `(if ...)` on choices, in `~ if` blocks and in `{if ...}` inside text.

| Condition | True when |
| --- | --- |
| `has lantern`, `has 10 gold` | The player carries at least that many. |
| `knows Stealth` | The player picked that proficiency. |
| `visited cellar` | The player has been to that scene. |
| `met_keeper` | That flag is set (or the number isn't 0). |
| `wits >= 13` | Compare a stat: might, agility, endurance, wits, nerve, presence. |
| `trust > 2`, `mood == "angry"` | Compare a value. Operators: `==` `!=` `<` `<=` `>` `>=`. |
| `count(gold) >= 5`, `visits(cellar) > 2` | Item counts and how many times a scene was entered. |

Combine them with `and`, `or`, `not` and brackets: `has lantern and not (visited cellar or trust < 2)`.

## Branching blocks

`~ if` runs the indented lines under it only when the condition holds. Add `~ elif` and `~ else` at the same indent:

```
~ if trust >= 3
  The keeper hands you the key.
  ~ give brass_key
~ elif trust >= 1
  The keeper hesitates.
~ else
  The keeper shuts the door in your face.
```

`~ if` works inside scenes and inside choices, and can be nested.

## Dice

`~ test` rolls a twenty-sided die, adds a bonus from one of the player's stats, and picks a branch by the total:

```
* Climb the cliff
  ~ test agility + Climbing
    crit: You reach the top with style to spare. -> summit
    success: -> summit
    partial:
      You make it, scraped and shaking.
      ~ stat endurance -1
      -> summit
    fail: You slide back down to the beach. -> beach
```

- The total is the d20 roll, plus (stat − 10) ÷ 2 rounded down, plus 2 if the player has the named proficiency (`+ Climbing`).
- 1-7 is **fail**, 8-11 **partial**, 12-17 **success**, 18 and up **crit**. A natural 20 is always a crit and a natural 1 always fails.
- A number at the end makes a roll harder or easier: `~ test agility + Climbing - 2` takes 2 off the total, and `~ test wits + 3` adds 3. Up to 10 either way. Players see it in the roll.
- `success:` and `fail:` are required. A missing `crit:` uses the success branch, and a missing `partial:` uses it too.
- `crit, success:` gives two outcomes the same lines.
- Text and a `->` can share the outcome line, as in `fail: You slide back down. -> beach`.

Players see each roll on the page, so the lines after a test read as its result.

**Fair retries.** A roll inside a choice that doesn't move anywhere can be tried again forever, while a `[once]` roll is gone after one failure. To allow a few tries, count them:

```
* (if tries < 3 and not opened) Pick the lock
  ~ set tries += 1
  ~ test agility + Lockwork
    success:
      The lock clicks.
      ~ set opened
    fail: A pin slips. {if tries < 3: You could try again. | Your fingers are too cold now.}
```

## Inserting text

Curly braces insert something into a line:

| Insert | Shows |
| --- | --- |
| `{name}` | The character's name. |
| `{they}` `{them}` `{their}` `{themself}` | The character's pronouns. Capitalise for the start of a sentence: `{They}`. |
| `{is}` `{was}` `{has}` `{does}` | A verb that agrees with the pronouns: `{They} {is} late` reads "She is late" or "They are late". `{are}`, `{were}`, `{have}`, `{do}` work the same. |
| `{trust}`, `{wits}`, `{count(gold)}` | A value, stat or item count. |
| `{if has lantern: The path glows.}` | Text only when the condition holds. |
| `{if trust > 2: warmly \| coldly}` | One text or the other. |

Inserts can sit against other letters: `{They} {have}n't slept` reads "She hasn't slept". An `{if ...}` can hold another `{if ...}`: `{if has lantern: The path glows. | {if wits >= 13: You feel your way. | You stumble.}}`.

Write `\{` for a literal brace. `*stars*` around words show as italics in the web player.

## Characters and stats

Players build a character with six stats from 8 to 16, using a point budget, and pick skills from your story's list (two unless you set `picks:`). Fewer picks from a longer list make each character more distinct; a story where every skill matters can set `picks:` to the length of the list. Ten in a stat is average and gives no bonus; 16 gives +3. Keep this in mind when you write conditions: `wits >= 14` is a character built around wits, while `wits >= 12` is anyone who put a few points there.

## Checking a story

The editor checks your story as you type. It reports errors (the story can't run) and warnings (it can run, but something looks wrong):

- a scene nothing links to;
- a name that's read but never set;
- a scene where every choice can be locked;
- an item nobody can get, or one nothing ever checks for or takes;
- a skill players can pick that no roll or condition uses.

For the locked-choices warning, the checker can't tell when your conditions cover every case; one choice without a condition, even one that only adds a line of description, settles it.

**Test runs** in the editor play ten random games with the script as it stands, saved or not. Each game uses a different archetype and pair of skills, real dice and random choices. You see which endings they reached, any game that hit a dead end or went in circles, the endings and scenes nobody reached, and each game's path from scene to scene. Every batch is different, so run it a few times to see the whole shape of a story.

## Putting it on the shelf

When you publish, Crux reads your story's prose and puts it on the shelf straight away if it is:

- mostly in English (a goblin can speak Goblin, and a spell can be in Latin, as long as the story around them is English);
- free of slurs and explicit sexual content (swearing is fine);
- free of links.

A story that trips one of these checks waits for a moderator instead. The editor shows which lines caught the check, and the moderator either puts it on the shelf or sends it back with a note. Changing a story that is already on the shelf works the same way: the version players see stays up until the new one is through.

Players can report a story they think breaks these rules. Reports don't take a story down; when several pile up, a moderator reads it and decides.
