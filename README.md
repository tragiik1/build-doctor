# <img src="crates/app/icons/128x128.png" alt="" width="48" align="center"> Mirrorbound

What makes you money in Path of Exile 2, and what your build really does.
Every number comes from Path of Building PoE2's
own calculation code, run headless on the exact LuaJIT build the PoB2 app
ships, and is checked against builds saved by the PoB2 app.

- Research, design and plan: [`docs/RESEARCH.md`](docs/RESEARCH.md)
- Running log of changes, tests and open questions: [`CHANGES.md`](CHANGES.md)

## Desktop app

Download `Mirrorbound.zip` from
[the latest release](https://github.com/tragiik1/mirrorbound/releases/latest),
extract it anywhere you can write to (not Program Files), and run
`mirrorbound.exe` in the `Mirrorbound` folder. Everything stays in that
folder: the app, the command-line `mirrorbound-cli.exe`, and Path of Building in
`data` (installed on first start: about 1,100 files, ~50 MB, every file
verified). Moving or deleting the folder moves or removes all of it. The
single `mirrorbound.exe` from the release still works too; it keeps its
data in `%LOCALAPPDATA%\mirrorbound`, and the first start from the folder
moves an install from there into `data`.

It updates itself: when a newer release exists it offers "Update and
restart", checks each download's SHA-256 against the release and swaps the
app (and `mirrorbound-cli.exe` next to it) in place. Windows 11 already has the
WebView2 runtime it uses.

**Profit** (first in the sidebar, also on the home screen without a build)
is a journal of what makes you money. Start a session when you play, with
what you are doing ("Breach maps") and what you own in divines (exalts are
converted at the exchange's rate now); end it with what you own then. Over
sessions it ranks every strategy, and every build, by divines an hour:
your best earner, what is below your average, what loses you money. A
strategy is judged after an hour of play and no rate is shown under ten
minutes, so a lucky drop does not read as a strategy. Crafts, flips and
buys are logged as spent and worth now, and add up by kind, so you see
whether crafting actually pays you. "Your first mirror" shows the Mirror of
Kalandra's price on the exchange, what you own, and how many hours it takes
at your best measured rate. The areas you play come from the game's own
log file (`Client.txt` under `logs` in the Path of Exile 2 folder, found in
the standalone and every Steam library, or a path you give): it is only
read; nothing touches the game. Kept in `journal.json` in the data folder.

The home screen lists your builds. Builds you save in Path of Building
(`Documents\Path of Building (PoE2)\Builds`, or the save path set in its
options) appear there on their own, newest first, with no code to copy; each
opens as last saved. Save it again in PoB and Mirrorbound says so, with a
Reload button; after a reload, "What changed since the last version" lists
every number that moved, before and after, all PoB's.
A PoB code or a pobb.in, poe.ninja, maxroll or poe2db link works too, and a
build opened that way is kept in the list; Ctrl+V anywhere on the home
screen opens a copied code or link. "Open an example build" shows
everything on a level 94 Shaman without a build of your own. For each build:

- **Your build** (the first page): the coach. What your numbers mean and
  what to do, in order: each step says why (the mechanic, with your
  numbers), how (including where the stat rolls on gear), what PoB says it
  changes, and links its source.
- **Ask the coach**: any question about your build, answered by Claude
  (Anthropic's AI) working through Path of Building. It tests a change in
  PoB before it recommends it, looks uniques and gems up in PoB's game data,
  and searches only the PoE2 wiki, poe2db, pathofexile.com, maxroll and
  mobalytics, citing what it uses. Every number in an answer is checked
  against PoB's results and the cited passages; any it cannot trace is
  marked. It runs on your own Anthropic API key (kept in Windows Credential
  Manager), and each answer shows what it cost. With no build open it
  still answers questions about items, gems, mechanics and the market; it
  just cannot calculate a build.
- **In-game overlay**: copy an item in game with the game's own Ctrl+C
  and a card at the top right says, for each slot it fits, whether it is
  an upgrade for your open build (DPS, Total EHP and smallest max hit, as
  PoB calculates them). Ctrl+Shift+D shows your build card: key numbers,
  resistances and the next three steps. Run the game in Windowed
  Fullscreen. The overlay never touches the game: it sends no keys, reads
  no memory, takes no clicks or focus, and reads only item text you copy.
  It can be switched off on its page. Ctrl+Shift+F copies a vendor and
  stash search for what your build needs (its missing resistances, the
  skill levels worth most), to paste with Ctrl+V into the game's search; the
  same string is on Your build.
- **Market timing** (no build needed): what to sell, hold and buy on each
  day of a league. From GGG's public record of every Currency Exchange
  trade, it shows today's prices (volume-weighted over the last hours of
  real trades) and, for each currency, what it did from this day of the
  past challenge leagues on: the median change in Divine Orbs and how many
  leagues agree. A rule shows only when past leagues agree, and only from
  day 2 to day 12, where the rules were tested to hold: leaving each past
  league out in turn, they were right 67-85% of the time against a league
  they were not built from. The page states the tested figure for the day.
  "League start" plans a new league day by day.
- **Diagnosis**: every finding, measured. Elemental resistances
  below their maximum, chaos resistance one mod at a time, hit chance below
  100%, each with the amount needed and what PoB says it changes; a
  resistance penalty that is not the endgame one; PoB's warnings that
  concern skills you use; and what one more skill level of each kind is
  worth.
- **Gear upgrades** (each item shown with its art, from poe2db.tw): pick a slot; PoB measures what every stat that can
  roll there is worth to your build, then opens a trade search that lists
  items for sale best first. The league defaults to the challenge league
  trading most on the Currency Exchange (GGG's public history, the same names
  the trade site uses); type another to change it.
- **Check an item**: paste an item copied in game with Ctrl+C. PoB equips
  it, exactly as written, in each slot it fits and shows what changes:
  damage, survival, resistances, and any requirement it breaks.
- **Stats**: your stats as PoB calculates them, whether PoB reproduces the
  build's saved numbers exactly, the conditions they assume and the mods PoB
  cannot read.
- **Realistic numbers**: what each assumed condition is worth; tick the ones
  you keep up.
- **Passive tree plan**: the best point-neutral swaps, step by step, each
  confirmed by PoB, with the final tree as a PoB code to copy.

To build it yourself: `cargo build --release -p mirrorbound`.

## Build

Needs Rust 1.88+ and a C compiler (MSVC on Windows, via Visual Studio Build
Tools; gcc or clang elsewhere).

```
cargo build --release
```

The binary is `target/release/mirrorbound-cli` (`mirrorbound-cli.exe` on Windows).

## Use

```
mirrorbound-cli engine install                # download PoB2 0.23.1 and verify every file
mirrorbound-cli check <code | file | link>    # calculate a build, compare with its saved stats
mirrorbound-cli check <...> --all             # every stat PoB produced, exactly as PoB wrote it
mirrorbound-cli coach <build>                 # what to do, in order, and why
mirrorbound-cli ask <build> "<question>"      # the AI coach (ANTHROPIC_API_KEY; billed to that account)
mirrorbound-cli unique "<name>"               # a unique's text from PoB's data, ready for mirrorbound-cli item
mirrorbound-cli market [--league <name>]      # exchange prices now, and what each currency did from this day of past leagues
mirrorbound-cli market --day 2                # the same for day 2 of a new league, without reading today's market
mirrorbound-cli market-study --out <dir> [--names]
                                              # measure the past leagues again from GGG's exchange history
mirrorbound-cli diagnose <build>              # what to fix first, each fix measured by PoB
mirrorbound-cli item <build> <item.txt>       # is this item an upgrade? (- reads it from stdin)
mirrorbound-cli gear <build> [--slot "Ring 1" --league Standard]
                                              # what each gear stat is worth, and a trade search link
mirrorbound-cli realistic <build>             # numbers without the combat conditions the build assumes
mirrorbound-cli realistic <build> --keep shocked --keep "skill recently"
                                              # ...keeping only the ones you really sustain
mirrorbound-cli todo <build> [--keep …]       # passive tree plan: best point-neutral swaps, step by step
mirrorbound-cli todo <build> --goal survival --export plan.pob
                                              # ...for survival, final tree saved as a PoB code
mirrorbound-cli audit <build> [--all] # redo every what-if from an edited build file and compare
mirrorbound-cli verify                        # precision gate over fixtures/
mirrorbound-cli verify --sweep                # which PoB releases reproduce which fixtures
```

Links from pobb.in, poe.ninja (`/poe2/pob/`), maxroll (`/poe2/pob/`) and
poe2db (`/pob/`) are accepted. PoB installs live in the `data` folder next to
the program when there is one, otherwise in `%LOCALAPPDATA%\mirrorbound` on
Windows (override with `--data-dir` or `MIRRORBOUND_DATA_DIR`).

## Precision

`mirrorbound-cli verify` loads every fixture build and requires PoB's freshly computed
stats to equal the stats the PoB2 app saved in it, string for string. A build
whose numbers keep changing between recalculations (a PoB bug), or that PoB
cannot load properly (for example an unknown passive tree), is refused with
PoB's reason, never reported.

`mirrorbound-cli audit` checks Mirrorbound's own numbers. The app works its
what-ifs out in memory (a resistance raised, a skill level added, a combat
condition switched off) and puts the build back each time. The audit redoes
each one the slow way: it writes the change into a copy of the build file
(the line in Custom Modifiers, or the option saved switched off) and loads
that file into fresh PoB engines that never ran a what-if. Every number must
be equal, not close. The app runs the same check from Stats, Check the maths.

Stats also has Compare with the game: type the numbers from the in-game
character panel and it shows which match PoB, and what in the build can
explain the ones that do not (its resistance penalty setting, mods PoB
cannot read, conditions PoB counts as always on, a build older than the
character).

`mirrorbound-cli check` also shows what every number depends on: the configuration
the build assumes (enemy Shocked, Frozen, boss type …) and the item mods PoB
cannot parse, which no number includes.

## Tests

```
cargo test                                                     # unit tests
MIRRORBOUND_POB_DIR=<install> cargo test -p pob -- --include-ignored  # engine: sandbox, determinism
mirrorbound-cli verify                                         # precision gate
```

CI runs all three on Windows and Linux.

This product isn't affiliated with or endorsed by Grinding Gear Games in any way.
