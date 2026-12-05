# <img src="crates/app/icons/128x128.png" alt="" height="40" align="top"> Mirrorbound

[**Download for Windows**](https://github.com/tragiik1/mirrorbound/releases/latest/download/Mirrorbound.zip) · [Releases](https://github.com/tragiik1/mirrorbound/releases) · [Changes](CHANGES.md)

## Make money

| Page | What it does |
| --- | --- |
| **Profit** | Divines an hour for every strategy, build, craft and flip you try. It learns what pays you and counts down to your first mirror. |
| **Market** | What to sell, hold and buy on each day of a league, from every past league's trades. |

## Level fast

| Page | What it does |
| --- | --- |
| **Campaign** | A live-split route for Act 1 in 30 minutes, after [GuyThatDies' guide](https://mobalytics.gg/poe-2/guides/act-1-guide-guythatdies). Steps move on by themselves as you enter each zone; split times and your best run are kept. Add your own routes too. |

## Improve your build

| Page | What it does |
| --- | --- |
| **Build** | What to fix first, in order, and what builds you paste do that yours does not. Every gain is measured by Path of Building. |
| **Diagnosis** | Problems, fixes and what one more skill level is worth. |
| **Gear** | What each stat is worth to you, and a trade search ranked by it. |
| **Items** | Upgrade or not, slot by slot, for any item you copy in game. |
| **Tree** | Point-neutral respecs, step by step. |
| **Conditions** | Your numbers without the combat conditions PoB assumes. |
| **Stats** | Every number PoB gives, checked against the game. |
| **Assistant** | Answers from your build and cited sources, on your own Claude API key. |

## In game

| Key | What it does |
| --- | --- |
| `Ctrl+C` on an item | Upgrade or not, over the game |
| `Ctrl+Shift+D` | Your build card: key numbers, resistances, next steps |
| `Ctrl+Shift+F` | Copies a vendor and stash search for what your build needs |
| `Num +` / `Num −` | Next / previous campaign step, while a route runs (change them in Settings; a mouse side button works too) |

Run the game in Windowed Fullscreen.

## Install

1. Download **Mirrorbound.zip**.
2. Extract it anywhere you can write to (not Program Files).
3. Run **mirrorbound.exe** in the Mirrorbound folder.

It sets up Path of Building on first start, can add itself to the Start menu, the desktop and Windows start-up, and updates itself. Closed, it waits in the tray (the taskbar's hidden icons) so the overlay keeps working; right-click the mirror there to quit.

## Accurate by design

- **PoB's maths:** every test build reproduces the PoB app's saved stats exactly.
- **Mirrorbound's maths:** *Stats → Check the maths* redoes every what-if from an edited build file in a fresh PoB. Every number must be equal.
- **Your character:** *Stats → Compare with the game* checks PoB against your in-game character panel.

## Plays by GGG's rules

It never reads game memory, never sends input to the game and never asks for your session cookie. The overlay reads only what you copy, and Profit and Campaign read only the game's own log file.

<details>
<summary><b>Good to know</b></summary>

- **Your builds:** builds you save in Path of Building appear on the home screen by themselves. A PoB code or a pobb.in, poe.ninja, maxroll or poe2db link works too; Ctrl+V anywhere on the home screen opens one.
- **One folder:** the app, `mirrorbound-cli.exe` and Path of Building (in `data`, about 50 MB, every file verified) all stay in the Mirrorbound folder. Move or delete the folder to move or remove everything.
- **Updates:** each download is checked against the release's SHA-256 before anything is replaced.
- **Profit sessions:** type what you own in divines at the start and end (exalts convert at today's exchange rate). A strategy is judged after an hour of play, and no rate shows under ten minutes. Areas come from `Client.txt` in the game's `logs` folder.
- **Shortcuts:** Ctrl+K searches pages, builds and actions. Ctrl+1 to Ctrl+9 open the pages in the sidebar, Ctrl+, opens Settings.
- **Settings:** Start menu, desktop and start-with-Windows shortcuts, whether closing keeps it in the tray, and the data folder. Starting it again while it runs brings up the running copy.

</details>

<details>
<summary><b>Command line</b></summary>

```
mirrorbound-cli engine install               # download Path of Building and verify every file
mirrorbound-cli check <code | file | link>   # calculate a build, compare with its saved stats
mirrorbound-cli coach <build>                # what to do, in order, and why
mirrorbound-cli diagnose <build>             # what to fix first, each fix measured
mirrorbound-cli item <build> <item.txt>      # is this item an upgrade?
mirrorbound-cli gear <build> --slot "Ring 1" # what each stat is worth, and a trade link
mirrorbound-cli realistic <build>            # numbers without assumed combat conditions
mirrorbound-cli todo <build>                 # passive tree plan, step by step
mirrorbound-cli market                       # exchange prices now, and what past leagues did
mirrorbound-cli ask <build> "<question>"     # the assistant (ANTHROPIC_API_KEY)
mirrorbound-cli audit <build>                # redo every what-if from an edited build file
mirrorbound-cli verify                       # precision gate over fixtures/
```

`mirrorbound-cli --help` lists every command and option.

</details>

<details>
<summary><b>Build from source</b></summary>

Needs Rust 1.88+ and a C compiler (MSVC on Windows; gcc or clang elsewhere).

```
cargo build --release                  # mirrorbound and mirrorbound-cli
cargo test                             # unit tests
mirrorbound-cli verify                 # precision gate
MIRRORBOUND_POB_DIR=<install> cargo test -p pob -- --include-ignored   # engine tests
```

CI runs all of them on Windows and Linux. Design notes: [`docs/RESEARCH.md`](docs/RESEARCH.md).

</details>

<sub>Not affiliated with or endorsed by Grinding Gear Games.</sub>
