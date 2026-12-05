# CHANGES

Running log so any session can pick up where the last stopped.
Newest first.

## 2026-12-05: Compared with top players (M6 Transplant)

**Asked:** compare the build with up to 10 reference builds of the same
main skill and ascendancy, measure every difference in the player's own
build, and show only what the player can use, with the level gap handled.
First check whether poe.ninja's builds API may be used.

- Rules check: poe.ninja's API docs (https://poe.ninja/docs/api) still say
  the builds, character, Path of Building and auth endpoints are internal
  and not for third-party use; only the economy endpoints are public.
  poe.ninja answers automated fetches with 403, and its build search has
  been behind Cloudflare since 2026-11-18. So nothing is fetched from
  poe.ninja's builds: the player pastes the builds (PoB codes, which
  poe.ninja's "Export to PoB" gives, or pobb.in or maxroll links).
- Build page: a "Compared with top players" section under the fixes. A box
  for up to 10 builds, one per line, and Compare. Results: usable now,
  ranked like the fixes above (cost first, then score) with "Show the
  working"; "Only one build has these" (with 3 or more builds), "Later, at
  a higher level" (each with the level it needs) and "Popular, not
  measured" (half or more of the builds have it and PoB gives it no value
  in the player's build; listed, never ranked), each folded. Each upgrade
  says how many of the builds have it.
- Refused: a build with another main skill or ascendancy is not compared,
  and the page says what it is and why; with none left the comparison
  stops and says so.
- Differences, each measured with PoB's full calculation in the player's
  build, kept only at a score of 2 or more and only without a new PoB
  warning or a capped resistance going below its cap:
  - supports on the main skill the player lacks (a lower tier of one the
    player has is skipped), each tried in every support socket, the best
    one measured; costs as on the fixes (free when socketed in a
    switched-off group, else the uncut gem with its exchange price);
  - the main skill gem's level: up to what the character can use now, the
    references' level under "later" when the level requirement is the
    limit;
  - passive nodes: the references' nodes the player lacks, each with its
    path from the player's tree, refunding the player's cheapest nodes for
    the same points (nodes most of the builds keep are never refunded), so
    nothing needs more points than the character has;
  - ascendancy notables, one for one;
  - gear mods: groups the references roll in that slot (rings counted as
    one), added in a free affix slot or in place of the item's cheapest
    mod of that kind (never movement speed, nor a mod most builds share),
    and tiers of a mod the item has where a reference has a higher tier.
    The tier offered is the best one the character's level can wear (PoB's
    rule: an item needs 80% of its highest mod's level), not the
    reference's; the top tier goes under "later" with the level it needs.
    Trade links ask for that tier's lowest roll and an item level
    requirement no higher than the character's (or the level shown under
    "later");
  - uniques the references wear, at the middle of each roll range from
    PoB's data, in each slot of that kind; under "later" when their level
    requirement is above the character's. Trade link by name.
- Defence weighting is the fixes' (double with a resistance under the cap
  or a weak max hit), shared code now.
- README: the Build row mentions the comparison.
- Speed: a new pool call loads different builds on different engines, so
  10 references are read at once (10 builds: 52 s before, 21 s after; one
  build: about 13-26 s).
- CLI: `mirrorbound-cli transplant <build> <reference>...` (up to 10,
  `--league`, `--offline`, `--json`).
- Proof (`crates/analysis/tests/transplant.rs`): from the Oracle
  character, a weaker copy with its best support swapped for a weak one, a
  notable refunded for a dead path of the same points and its most
  valuable gear mod put down to the best tier a level 30 character could
  wear; compared with the original, each of the three is in the top
  three. The same copy at level 30 and 55: nothing in "usable now" or
  "only one build" needs more than the character's level, and everything
  under "later" needs more. A build of another ascendancy and skill is
  refused alone and next to a valid one.
- Fixed on the way: a mod tier was offered as an upgrade when the
  reference had the same tier; a passive swap was measured on its end node
  only (longer paths would have failed the same-points check).

**Checked:** workspace tests; PoB-backed tests (pob 42, fixes 2,
transplant 3) all pass; clippy and rustfmt clean; the Build page section
rendered in Playwright with a recorded result (no console errors, no
horizontal overflow at the window's minimum width); two real Arc
Gemling builds (MEY40 against _hu1) give five usable upgrades.
**Not checked:** a real set of top-player builds (none of the fixtures
share skill and ascendancy beyond one pair, and fetching them would mean
poe.ninja); the trade site's level filter (`req_filters.lvl.max`) is
taken from the site's query format, not tried live; whether PoE2 support
gems carry a character level requirement (PoB reports 0 for the ones
seen, so none went to "later"); ascendancy and unique differences have no
planted test (the fixtures had none to compare); the app was not run
under Tauri, only the page in Playwright with recorded replies.

## 2026-12-04: Build page rework, M5 and M6: the page and the proof

**Asked:** the Build page answers "what should I change, in what order, and
what will I get", every fix measured; proof by planted mistakes.

- Build page: one sentence on the biggest problem, then "Do these in this
  order" (five fixes, the rest folded under "N more"). Each fix says what
  to do, where, what it gets, what it costs and what it gives up, with
  "Show the working": the exact change, PoB's numbers before and after,
  the PoB version and the conditions assumed. The two filler steps, "How
  your build works", the glossary and the long verdict paragraphs are
  gone; combat conditions are a flag on the fixes that depend on them.
- Empty affix slots: a worn rare with two or more empty prefix (or suffix)
  slots gets one fix that fills them all with the best mods that do not
  share a stat ("Get a body armour that also has A, B and C"). When that is
  worth 10 points or more it is the build's problem and ranks first. The
  best free-slot addition is always weighed, not only when the best swap
  gives up a resistance.
- Passive tree for totem builds: the tree plan (and gear values) used
  combined DPS, which PoB leaves at 0 for totems, so the plan stopped with
  "no damage". It falls back to hit DPS now.
- Planted mistakes (`crates/analysis/tests/fixes.rs`): from the Oracle
  character, a skill gem 5 levels low, its best support swapped for a weak
  one, a resistance mod removed, the body armour stripped of its prefixes,
  and a notable swapped for a dead path of the same points. Each must be
  in the top three fixes. A second test checks that every fix shown has
  PoB's before and after and that they differ.

- From the review of the top three fixes on every fixture: a resistance or
  attribute fix shows that stat before and after ("Cold Resistance 55% →
  68% (cap 75%)") instead of a bare +0.0%; a fix that needs PoB's combat
  conditions ranks by its score without them (Fork for Biting Frost II on
  1B7 was first at +68%, +0% without them); a tree respec that drops a
  keystone says PoB cannot tell whether the build still plays without it;
  empty affix slots count as the problem from 20 points (was 10, which put
  two small helmet and gloves gains above a 64-point respec); "boots" and
  "gloves" read without "a". A fix worth under 2 without the conditions
  goes after the rest. Movement speed is never the mod given up (PoB gives
  it no value; on 1B7 the boots fix was giving up 30% movement speed).

**Checked:** both tests pass (`--include-ignored`, about 3 minutes);
clippy clean with `-D warnings`; workspace and UI tests pass.
Run times, 4 workers, offline prices (fixes on the page / with the tree
search after them): 1B7 42.9 / 88.7 s, 7occ 47.1 / 82.3, MEY40 26.4 /
53.7, N1xMb 25.2 / 42.9, NMF0l 17.7 / 33.0, OkpIH 11.6 / 37.1, PHReoz 37.8
/ 84.6, RPK1k 5.6 / 24.6, WbdB 6.5 / 23.0 (it showed only an error
before), _hu1 18.0 / 41.7, e7sIg 20.2 / 37.2, maxroll 38.3 / 62.3, tCrVW
34.6 / 67.3, the Oracle character 16.6 / 37.1. The fixes are on the page
in under a minute on every build; the tree search takes up to 47 s more
on five of them (most of it screening every passive within 6 points; 4
points saved only 6 s). The Build page renders in Chromium with recorded
results, no overflow at the window's minimum width.
Could not check: real poe.ninja characters. Its builds and character
endpoints are internal and not for third-party use (its API docs say so),
and GGG has no PoE2 ladder API, so those fixtures need codes from you.
Windows-only behaviour (the installer, overlay hotkeys) is not run here.
Exchange prices were offline in these runs.

## 2026-12-04: Build page rework, M3 and M4: measured fixes, scored and ranked

- New `analysis::fixes` (and `mirrorbound-cli fixes`): real changes made on
  a copy of the build and measured by PoB's full calculation.
  - Support gems on the main skill: every support PoB says fits, at the
    highest tier of each family, swapped for the support that costs least
    to drop. Higher tiers of supports already socketed, in every group that
    affects the main skill or defence.
  - Skill gem level (the highest the character's level allows) and quality.
  - Gear: for each worn rare, every mod its base can roll at its item
    level, put in place of the mod that costs least to give up ("replace X
    on your Y with Z"), or in a free prefix or suffix slot. Each comes with
    a trade search for that base with the new mod.
  - Spirit over budget: each persistent skill switched off, with the Spirit
    it frees and what it costs; the cheapest that brings Spirit back to
    zero is the fix.
  - Attribute shortfall: the gear mod that covers it, measured; when none
    does, the page says so.
  - Passive tree: the plan's best one-step swap, same points, as a second
    stage (about a minute) so the rest shows first.
- Quick screens only rank (PoB's own fast calculator); every fix shown is a
  full PoB calculation. A change is left out when PoB warns about it (not
  enough mana, an unmet requirement) or when it takes a capped elemental
  resistance below the cap.
- Each fix is checked again without the build's combat conditions; when its
  gain moves, the fix says it depends on them and gives the numbers
  without.
- Score: % change in the main skill's damage (its hit DPS for skills PoB
  gives no DPS, such as Grim Pillars) plus % change in the smaller of Total
  EHP and smallest max hit, defence counted double when an elemental
  resistance is uncapped or a max hit is under 60% of the next type. Cost
  tags: free, gold (respec), currency (priced from the exchange: Uncut
  Support/Skill/Spirit Gem of the level, Gemcutter's Prism), trade (with a
  search link). Ranked by score within each tag, cheapest tags first. One
  fix per gem or item slot and per thing gained; other slots where the
  same mod gives the same gain are listed on it.
- Guide files (negative Spirit or four or more switched-off groups) are
  marked once; their Spirit is not made a fix.
- Bridge fixes found on the way: swapping an item that grants a skill
  reordered the skill groups; a minion support wrote its minion choice
  onto every gem in its group; changing a skill granted by a passive node
  left PoB's numbers changed. All three are put back now (the node-granted
  ones are simply not changed). Screens in a row skip the full re-check
  between them (it is made before anything else and at the end of each
  batch), and gear screens no longer work out Full DPS.

**Checked:** run time on every fixture and on the Oracle character, 4
workers: 5 to 46 s, all under a minute (the tree stage adds about a
minute, run after). The gear screen equals PoB's full calculation for
several swaps in a row; gem screens agree with settled results; every
build restores byte-identical. Could not check: exchange prices offline in
these runs (the costs then say "no exchange price"); poe.ninja's ladder
page is behind a browser challenge, so the real-character fixtures are
not in yet.

## 2026-12-04: Build page rework, M2: gem changes in the PoB bridge

- The bridge can now change gems on a copy of the build and let PoB
  recalculate: replace a gem (a support, any tier), add one, set a skill
  gem's level or quality, untick a gem, or untick a whole skill group. The
  build is put back exactly afterwards (checked byte-identical).
- It lists every skill group with its gems (PoB's tier, family, level
  data) and the support gems PoB says can support each group's skills.
- A fast screen tries many gems for one socket with PoB's own quick
  calculator (the one its gem picker sorts by): about 15 to 100 ms a gem
  instead of 2 s. A screen only ranks; every change shown is redone in
  full.

**Checked:** each kind of change alters PoB's numbers, is written into the
build file, and a fresh PoB loading that file gets exactly the same stats;
the build is restored byte-identical after each; a bad group or gem id is
refused and leaves the build as it was; the screen's best support swap and
its "support off" value equal a full settled recalculation exactly. Found
and fixed on the way: calculating with a gem leaves fields on it (a minion
choice), so the screen now puts every field back.

## 2026-12-04: Build page rework, M1: every build settles

**Asked:** make the Build page say what to change, in order, measured, with
cost; first get the builds that only showed an error to show results.

- Cause found: from PoB2 0.22 on, saving an item writes a socketed rune or
  soul core line with the item's "increased effect of Socketed Augment
  Items" already applied, then reads that text back as the base. When PoB
  cannot match the line to known runes, the next save scales it again, so
  each save compounds it (Darkness Enthroned's "+99 to Spirit" grew past
  11,000). The bridge now writes such lines as they stand; PoB's
  calculation, which applies the effect once, is untouched. The three
  Darkness Enthroned fixtures (two Arc Gemlings and a Mana Gemling) now
  settle in one or two passes and give the same numbers on every reload.
- Not reported to PoB, as decided earlier.

**Checked:** fixture suite exact on PoB 0.20.0, 0.21.0 and 0.21.1 (20 of 20,
the releases where these builds never looped, so the change alters no
number that was right before) and 0.23.1; new regression test (settles,
rune line kept as written, reload gives identical stats). Not checked: that
0.23.1's numbers for these three match a PoB app that opened them once
without saving (no PoB app here); by the code, they are that first
calculation.

## 2026-12-03: The run card moves to the left

**Asked:** move the campaign overlay off the quest tracker and minimap, to
an empty spot.

- The run card has a small window of its own at the left edge of the
  screen, its foot at 62% of the screen's height: above the chat, on the
  empty wall most scenes have there. It grows upward when a missed bonus
  shows. Item verdicts and the build card stay at the right.

**Checked:** on screen: the run card's window sits at the left edge with
the card at its foot; the right-hand overlay stays empty until an item
or the build card shows; clippy and UI tests.

## 2026-12-03: Mouse side buttons for campaign steps

**Asked:** use the mouse buttons for the campaign's next step.

- Settings → Campaign takes a mouse side button (Mouse 4, Mouse 5) for
  next or previous step, as well as a key. The overlay shows it
  ("Mouse 5 when done").
- Windows has no hotkey for a mouse button, so while a route runs with a
  side button chosen, a low-level mouse hook watches for it, on a thread
  of its own. It only looks: every click still reaches the game, nothing
  is sent, and it is let go as soon as the run ends. While a key is being
  chosen, the same hook tells Settings which side button was pressed.

**Checked:** settings test (side buttons stored, the same one refused for
both); labels and button mapping tested; the Windows hook code
type-checked and linted for the Windows target; clippy, Rust and UI
tests. Not checked here: the hook on a real Windows desktop (this test
machine runs Linux).

## 2026-12-03: No system title bar

**Asked:** remove the Windows title bar (it repeated the name, did not
match and was not black); keep minimise, maximise and close, matching.

- The window has no system title bar. The app's own top bar takes its
  place: drag it to move the window; minimise, maximise (restore when
  maximised) and close sit at its right, in the app's colours, with close
  turning red on hover as in Windows. Close still follows Settings →
  Close to tray.
- The saved window state no longer restores the old title bar.

**Checked:** under a window manager: maximise and restore change the
window size and swap the icon, the bar drags the window, close keeps the
app in the tray; UI tests, DOM diff browser test, clippy.

## 2026-12-03: Black, and page names in the sidebar

**Asked:** names next to the sidebar icons again, now that there are fewer
pages; black instead of navy.

- **Sidebar:** each page shows its icon and name. Hovering one shows its
  count or state and its key (Ctrl+1 to Ctrl+9, Ctrl+, for Settings).
  The top bar's "where you are" now starts in line with the page.
- **Black:** neutral black and greys in the app, the overlay and the
  window behind them; the gold accent stays.

**Checked:** on screen (Builds, Build, Diagnosis with a hover note,
Profit, the overlay's run card); UI tests, DOM diff browser test, clippy.

## 2026-12-03: Ink design

**Asked:** design A "Ink" for the whole app, with B "Vault" text (Cinzel
for page titles, Inter for everything else) and the L1 logo; spacing and
alignment exact.

- **Colours:** deep navy ink with one gold accent. Flat panels with
  hairline borders and 6px corners; solid gold primary buttons.
- **Type:** Cinzel 600 for page titles, Inter for the rest. Both are
  bundled (`crates/app/ui/fonts`, SIL Open Font License), so nothing
  loads from the web.
- **Logo:** the mirror and MIRRORBOUND in Cinzel, top left; it opens
  Builds.
- **Layout:** a top bar (logo, where you are, search, update) and a slim
  icon rail. Hovering an icon names the page, with its count or state
  and its key. The home screen sits inside the same frame.
- **Ctrl+K:** one search over pages, builds and actions (reload, close
  the build, example build, check for updates, data folder). Arrow keys,
  Enter, Esc.
- **One-word pages:** Builds, Build, Diagnosis, Gear, Items, Tree,
  Conditions, Stats, Profit, Campaign, Assistant, Market, Overlay,
  Settings.
- **Spacing:** every panel has the same 18px inner edge; inputs,
  selects, segmented controls and buttons are all 30px (small ones
  26px). The two Profit tables share column widths. On Conditions, each
  column title sits over its number.
- The in-game overlay uses the same colours and Inter.

**Checked:** every page, the command bar, the build card, the run card
and the first-start screen on screen at 1280x820; clippy, Rust tests,
UI unit tests, DOM diff browser test.

## 2026-12-03: Your own campaign keys, and Check for updates

**Asked:** change the campaign's next-step key and make it changeable in
Settings; a Check for updates button.

- **Campaign keys:** next and previous step default to **Num +** and
  **Num −** (one key each, free in the game, what speedrun splitters use).
  Settings → Campaign: click a key, press the new one. Refused with a
  reason: the same key for both, keys the game needs (Esc, Enter, Space,
  Tab, Backspace) and the overlay's own keys. The keys are let go while a
  new one is chosen, so the press reaches the page, and taken back after.
  The overlay and Campaign page show whichever keys are set.
- **Check for updates:** Settings → About. Says "up to date", offers
  "Update to x.y.z", or says why it could not check.
- Ctrl+, opens Settings while something is working, too.

**Checked:** settings test (defaults, change, survive a restart, every
refusal); key labels tested; on screen: F9 set for next, F9 refused for
previous, Page Down set, then F9 and Page Down moved a running route
forward and back.

## 2026-12-03: Streamlined: icons, a Settings gear, no taglines

**Asked:** a more streamlined app, a settings icon and high-quality icons,
and every AI tagline gone for good ("How Mirrorbound sits on your PC").

- **Taglines removed:** the line under every page title (14 pages), the
  home screen's slogan, the descriptions on the home screen's tools and the
  sidebar's hover text. Long intros on Stats, the coach and skill levels cut
  to one plain line. The README's slogan too.
- **Icons:** Lucide's line icons (ISC licence) beside every page in the
  sidebar, tinted gold on the open page, and on the home screen's tools.
- **Settings is a gear:** bottom of the sidebar and top right of the home
  screen, or Ctrl+, from anywhere. Settings is down to plain labels in
  Shortcuts, Tray, Data and About; version numbers moved from the sidebar
  and home header into About.
- **Rule written down:** `CLAUDE.md` now holds the writing rules (no
  taglines, labels say what a thing is, Lucide icons only) so no later
  change brings them back.

## 2026-12-03: Campaign route: Act 1 on the overlay

**Asked:** a live split of GuyThatDies' "Act 1 in 30 minutes" guide so the
next thing to do is always on screen; automatic where possible, a key
otherwise. Act 2 from the same runner comes later.

**What it does:**

- **Campaign page** (Ctrl+2 with no build open): pick a route, Start, and
  the overlay shows the current step, its zone and level, what comes next,
  the clock and how far ahead or behind your best you are.
- **Moves on by itself:** a step that ends in a zone ends when the game's
  log (`Client.txt`) says you entered it. Steps the log cannot see (a boss
  kill) end on `Ctrl+Shift+N`; `Ctrl+Shift+B` goes back. Both keys are held
  only while a route runs, so they never block the game or other tools.
- **Never lost:** entering a zone further along jumps there. A trip to
  town only ends the step you are on (or forgotten key steps right before
  it), never skips ahead.
- **Missed bonuses:** walking past a step with a permanent bonus (+30
  Spirit, +20 life, resistances, weapon-set points) without ticking it asks
  "Did you get it, and where" on the overlay for a minute and a half, and
  keeps it marked on the Campaign page with an *I got it* button.
- **Splits and best:** each step's time is kept; finishing keeps your best
  run per route, shown as a delta on every step.
- **Your own routes:** paste a route in a short text format (sections,
  steps, `| bonus`, `-> Zone`) on the Campaign page.

**Accurate by design:** zone names and levels come from Path of Building's
own world-area data (the test checks every zone the route names exists, and
Freythorn's and Ogham Manor's levels). The route is written in our own words
with credit and a link to the guide. Where the guide says the Crowbell and
Una's Lute give passive points, the game data says *weapon set* passive
points; the route says what the data says.

**Fixed on the way:** a hotkey press could freeze route keys and zone
tracking (registering keys inside the key handler waited on its own lock);
handlers now hand the work to a thread.

**Checked:** 10 route tests (a player's full Act 1 with detours, town trips,
skips, bests, partial log lines), on screen on a simulated log: zones move
the overlay, the key moves it, a skipped Beira asks about the cold
resistance.

## 2026-12-01: Health check

**Asked:** optimise without breaking anything, make sure there are no
bugs, make the code good.

How: every check the project has, clippy's pedantic and nursery sets as a
pointer to suspicious code (241 hints: casts, held locks, file extensions,
string templates, clones), a read of the newest code, an escaping scan of
every value the interface inserts, dead-code scans of the interface's
functions and styles, and the end-to-end paths on screen.

**Bugs found and fixed:**

1. **Typed amounts read differently on different pages.** Four parsers:
   the profit journal stripped commas (a decimal comma, "1,5" divines, read
   as 15), the trade search's max price turned commas into points ("1,250"
   read as 1.25). Now one tested `parseAmount`: a comma before exactly
   three digits groups thousands, any other is the decimal point, and with
   both marks the last one is.
2. **Game-log lines lost for a session started before the log existed.**
   With no starting place kept, every read began again at the end of the
   file and nothing was ever recorded. Now the first read keeps its place.
3. **A save could be undone.** The game-log reader saved its copy after
   letting go of the journal's lock; a session ended in between could be
   written back as still running. It now saves while holding the lock.
4. **The same item copied again was ignored.** Repeats were dropped to
   filter tools that rewrite the clipboard, so re-checking an item after a
   build change showed nothing. Now only a repeat within a second is
   ignored.
5. **A slow check could replace the latest verdict.** Copies are checked in
   parallel; an earlier copy finishing last showed its verdict for the item
   copied after it. Each event now carries which copy it is about, and the
   overlay and Check an item keep only the latest. Checked on screen: two
   copies a second apart end on the second item.

**Checked and sound:** every `unwrap`/`expect` outside tests is an
invariant (one result per job, bundled data); every lock is held briefly
and every slow command runs off the window's thread; all outside text is
escaped; no unused functions or styles; the flagged casts are bounded.
One redundant copy of the item text removed.

**Proof nothing broke:** unit tests, all 37 engine tests, the precision
gate, both CI lint configurations, 15 interface tests, and the accuracy
audit across every build.

## 2026-12-01: Tray, shortcuts, one copy, Settings, a clean switch

**Asked:** it works; add Start menu and the like to setup, put it in the
taskbar's hidden icons, the switch looks off, clean up anything unclean.

- **Tray:** the mirror in the notification area. Click it to open the
  window; right-click for Open, Show build card, Quit. Closing the window
  keeps the app there (the overlay keeps working while you play), a setting
  that can be turned off to make closing quit. Without a tray icon, closing
  always quits, so the app is never running unseen.
- **One copy:** starting it again brings the running copy to the front
  instead of a second one (a named mutex on Windows). "Update and restart"
  releases it first, so the new copy is not turned away. Tested here with a
  session bus: the second start hands over and exits.
- **Shortcuts:** setup offers Start menu (ticked), desktop and start with
  Windows (in the tray, `--tray`); installs from before get a one-time
  "Add to the Start menu?" on the home screen. Settings switches each on or
  off. They are `.lnk` files written with `mslnk` (Windows only), rewritten
  at every start so they follow the folder if it moves.
- **Settings page** (sidebar, and the home screen header): shortcuts, the
  tray, the data folder with an Open button. Window size and position are
  still remembered, but not whether it was hidden, so quitting from the tray
  never makes the next start invisible.
- **Switch:** the knob was off-centre (a border inside the track and uneven
  offsets left 2 px on one side and 4 on the other) and dark on gold. Now
  3 px inside the track on every side, white on gold when on, with a focus
  ring.
- **Cleanup pass** over every page on screen: Profit verdicts shortened so
  they fit one line; the tree plan's controls sit in a panel like Gear's;
  the gear page drops its empty art frames when no item art can load.

## 2026-12-01: It would not open: two startup bugs fixed

**Reported:** the app does not open on the player's PC, with no message.

- **Closing the window did not quit the app.** The overlay is a second,
  invisible window that is always open, so closing the main window left the
  app running unseen (no taskbar entry). Closing the main window now quits.
- **A second start then died silently.** The overlay hotkeys were registered
  as the app started, and if Windows refused one (the hidden copy above
  still held Ctrl+Shift+D, or another program uses it) the whole app quit
  before a window appeared. "Update and restart" could hit the same thing
  when the new copy started before the old one let go. The hotkeys are now
  registered after start, each retried for five seconds; a key that stays
  taken is named on the overlay page with what to do, and the app runs.
- Any error that still stops the app at start is written to
  `startup-error.txt` in the data folder (the app has no console).
- Checked on screen: a second copy now opens and says the keys are taken; a
  close request to the main window ends the process.

## 2026-12-01: Renamed to Mirrorbound

**Asked:** it is no longer a build tool first but a get-rich tool: call it
Mirrorbound, use the Mirror of Kalandra art as the icon (a private tool),
rename the GitHub repository, and remove everything named after the old
name.

- **Names:** the app is `mirrorbound.exe` (crate `mirrorbound`), the
  command line `mirrorbound-cli.exe` (crate `mirrorbound-cli`, in
  `crates/cli`), the release `Mirrorbound.zip` with a `Mirrorbound` folder,
  the identifier `app.mirrorbound.desktop`, environment variables
  `MIRRORBOUND_*`, the data folder `mirrorbound`, the repository
  `tragiik1/mirrorbound`.
- **Icon:** the mirror art, cropped to the mirror and resized with Lanczos
  to every size the ICO and PNGs need, and a 96 px mark beside the name.
  The art is GGG's; the repository is public, so it is visible there.
- **Nothing lost in the move** (the old names survive only where they must):
  - the data folder from before (journal, builds, Path of Building, icons)
    is moved to the new name on first start, once; tested on real data;
  - the app's own folders (WebView storage, window position) likewise;
  - an API key saved under the old name in Windows Credential Manager is
    moved when first read; removing the key removes both;
  - copies from before the rename keep updating: each release also carries
    the app and the command line under their old file names, and
    `version.json` carries the command line's hash under both its new key
    (`cliSha256`) and the old one. The updater reads either and updates the
    command line under whichever name sits next to the app.
- Tests: the folder move (once, never over a newer folder), old and new
  `version.json`; engine 37 of 37, the precision gate exact.

## 2026-12-01: Profit journal: what makes you money, measured

**Asked:** the app is not giving them what they need; they want it to make
them rich, to learn from their mistakes ("what I've tried and whether it
worked"), and to get their first mirror. Could Exiled Exchange 2 be taken
or connected?

- **Exiled Exchange 2:** MIT licence (a fork of Awakened PoE Trade, Electron
  and Vue), so copying is allowed with the notice. Not merged: a different
  stack, no API to connect to, and its global keyboard hook points to it
  pressing Ctrl+C for the player, against this project's no-automated-input
  rule. Recommended running it alongside for price checks, and building
  what no tool has: the player's own measured earnings.
- **Mirror price:** 6,524 divines on the exchange (Forbidden Rites, day 88);
  773 to 4,268 on day 21 of past leagues (mirrorbound-cli market).
- **The journal** (`crates/app/src/journal.rs`, the Profit page): sessions
  (strategy, the open build, wealth typed at start and end in divines,
  exalts converted at the exchange's rate, pauses), ranked by divines an
  hour per strategy and per build with verdicts: best, above or below the
  average, losing, or not judged before an hour of play. No rate is shown
  under ten minutes (the first test showed 5,238 div an hour from 31
  seconds). Crafts, flips and buys as spent and worth now, totalled by
  kind. The mirror goal: price, owned, hours at the best measured rate.
- **Game log, chosen by the player:** areas played are read from
  `Client.txt` lines "You have entered X." added since the session started
  (a background thread every 2 s; the log's local time, the player's UTC
  offset from the UI; repeats within 5 s ignored; gaps over 2 h not
  counted). Found in the standalone install folders and every Steam library
  (from `libraryfolders.vdf`), or a pasted path. Read only. The line format
  is the one PoE has always written; to confirm on a real PoE2 log.
- Profit is first in the sidebar and on the home screen, with a banner
  while a session runs and its clock in the sidebar. Ctrl+1 to 4 work on
  the home screen too. Past strategies are one-click chips (a datalist's
  popup swallowed typing in testing).
- Tests: area-line and timestamp parsing, Steam libraries, area timing and
  repeats, ranking and verdicts, saving and reading back, decisions by kind,
  reading only new and whole log lines into the running session; format
  tests for durations and divines. Checked end to end in the app with a
  simulated game log and a week of seeded sessions.
- Pages: nothing hidden. Profit leads; the build pages stay, since a
  faster, safer build is what raises divines an hour, and the journal's
  by-build ranking now shows it.

## 2026-11-30: Proving the numbers: maths check, compare with the game

**Asked:** keep improving, even small things; smooth, fast, precise; how
can we confirm the data is actually accurate?

Three layers, each now checkable:

1. **PoB's own maths against the game's:** the precision gate (`mirrorbound-cli
   verify`), unchanged: PoB's fresh numbers equal the ones the PoB app saved,
   string for string.
2. **Mirrorbound's what-ifs against PoB:** new. The app works what-ifs out
   in memory (resistance raised, skill level added, condition switched off)
   and puts the build back each time. `mirrorbound-cli audit <build>` and the app's
   Stats → Check the maths redo every one the slow way: the change written
   into a copy of the build file (`config_xml::with_custom_mods`, or the
   option saved switched off), loaded into fresh engines that never ran a
   what-if, every number compared for exact equality.
3. **PoB against the character in game:** new. Stats → Compare with the
   game: type the character panel's numbers; each row says Same or the
   difference, and the reasons listed are facts about the build (all three
   elemental resistances off by the same amount → the resistance penalty
   setting, mods PoB cannot read, conditions counted as always on, an
   outdated tree, a build older than the character).

**What the audit found, and the fixes:**

- Run over all 20 builds here. Two disagreed (Lightning Arrow Deadeye and
  a fixture Infernalist): options PoB turns *on* by default ("seconds since
  Inevitable Crit" = 10, "Are you in Demon Form?" = yes). Clearing one in
  memory and leaving it out of a file are not the same: on load PoB puts its
  default back. The bridge now reports, per option, how a saved build
  switches it off (nothing, `boolean="false"`, `number="0"`, or not at all),
  and the audit writes that. Both builds then matched: 120 of 120 numbers.
- **"Elemental Conflux Element" was shown as a condition worth switching
  off,** with a loss. It is a pick-one list: PoB cannot switch it off, so
  that number described a state no build can be in. Options with no off
  state are now part of the fight simulated (like the enemy settings), not
  conditions.
- **A cleared number is not always none:** "Demonflame Stacks" cleared
  means PoB's placeholder 10, not 0. Realistic numbers now say so on the
  condition ("switched off, Path of Building counts 10"), CLI too.
- Final sweep: every build PoB can calculate matches exactly (16 builds,
  up to 120 numbers each). Four are refused, as before, because PoB's own
  numbers never settle on them.

**Smaller things:**

- The window opens where it was closed, at its size (the overlay keeps its
  own place).
- Ctrl+1 to Ctrl+9 go to the sidebar's pages, top to bottom; each page's
  tooltip names its key.
- The inline "working" row has a proper spinner.

## 2026-11-29: Build-aware vendor and stash search

**Asked:** what is worth taking from a paid PoE2 multi-tool shown on
YouTube; only high-quality ideas; nothing that looks vibe-coded.

The video ("This Changes Everything... - Best Path of Exile 2 Multi-Tool")
could not be opened from this session (YouTube, the tool's site and its
Patreon are blocked here); search results identify it as PoE2 MultiTool
(30+ tools: price checker, item, stash and regex overlays, poe.ninja
heatmaps, regex builders for vendors, waystones, tablets and relics,
campaign helpers, trade favourites, a crafting simulator, a selection
wheel; $3 to $9 a month for the paid tiers). Most of it exists free
elsewhere (price checking: Exiled Exchange 2) or is not what this app is
for. One idea is worth taking and making better: search strings for the
game's own search box. Theirs are generic; this one is built from what PoB
measured the build needs.

- **The search:** the resistances the diagnosis found below their maximum
  and the skill-level mod worth most to the build, as one regex of at most
  50 characters (what the vendor box takes; sources disagree on 50 or 250).
  E.g. `"chaos res|all projectile sk"`; the minion build gets
  `"(cold|ning) (res|and)|ental res|all minion sk"`. What does not fit is
  left out, least important first.
- **Each pattern was chosen against every mod line in PoB's item data**
  (3,283 lines): it catches every way the game writes the stat, dual
  resistances included ("+15% to Fire and Cold Resistances"); the unusual
  lines that also match (conditional or minion resistance on uniques and
  jewels, "Penetrates", "Maximum ... Resistance") are named in the code.
  Tests run the string as a regex over real lines: right ones in, wrong
  ones out, 50 characters at most.
- **Where:** Your build shows it with a Copy button; in game Ctrl+Shift+F
  puts it on the clipboard (through one clipboard handle kept for the app's
  life) and the overlay confirms what it highlights. The player pastes;
  nothing is typed into the game.
- UI checked for the usual generated look: no emoji or decorative symbols,
  no gradient text; the remaining gradients are functional (loading
  shimmer, condition bars, the item-art frame), shadows only on focus.

## 2026-11-29: In-game overlay

**Asked:** use the app as an overlay in game; only the most useful things;
really clean.

**Rules first.** GGG has never approved any tool; its line, relayed by
support, is that programs may not interact with the game client, and that
tools doing more than one action per keypress are not allowed; tools
entirely external to the game are tolerated. So the overlay is entirely
external: it sends no keys (the popular trade overlays press Ctrl+C for
you; this one does not), reads no memory, and is a window of its own,
click-through and never focusable. It reacts to the clipboard when the
player presses the game's own Ctrl+C on an item, and to its own hotkey.

What it shows, and nothing else:
- **Item verdict.** Copy an item and a card appears at the top right: the
  item (name in its rarity colour, its art), then for each slot it fits on
  the open build, what it would replace, a one-word verdict (Upgrade,
  Downgrade, Trade-off, No change) and the change in DPS, Total EHP and
  smallest max hit, all from PoB's item check (the same as Check an item,
  which receives the result too). It stays 15 s.
- **Build card**, Ctrl+Shift+D: Full DPS, Total EHP, smallest max hit and
  its type, the four resistances (amber when below the maximum, from the
  diagnosis), and the plan's next three steps.

How: a second Tauri window (transparent, undecorated, always on top, no
taskbar entry, focusable false, cursor events ignored) on the primary
monitor, always shown and empty until there is something to show (so it
never has to be shown again, which can take focus). The clipboard is
watched with the system's change notifications (`clipboard-master`;
Windows' clipboard listener, no polling); only text that starts with
"Item Class:" and has the item separator counts. The hotkey uses Tauri's
global-shortcut plugin. A page in the app, In-game overlay, explains the
setup (Windowed Fullscreen) and switches item checks off.

Checked on Linux under a virtual display, with a helper putting item text
on the clipboard as the game does: the checking card, then the verdicts
(a rare ring: Ring 2 Downgrade, DPS −7.3%, EHP −22.4%; Ring 1 Trade-off),
the build card on the hotkey, the result on Check an item. Not yet seen
over the game on Windows.

## 2026-11-29: Code audit: what AI-written code is known for, checked

**Asked:** people say AI code is full of issues; investigate ours, refine,
optimise.

Checked, with tools where they exist:
- **Strict lints** (`clippy::pedantic`): mostly style (missing backticks
  in docs, `#[must_use]`). The ones that can hide bugs were read one by one:
  exact float comparisons compare values from the same data (intended), and
  the casts are small date and count conversions. Nothing wrong.
- **Panics:** every `expect` outside tests guards an invariant (the engine
  pool returns one result per item; bundled data parses).
- **Security:** every outside string put into the page (build and item
  names, league names, poe2db, the coach's answers) goes through escaping;
  the coach's Markdown is escaped before formatting (now tested); paths are
  checked to stay in their folders; links open only on allowed sites.
- **Swallowed errors:** each is a deliberate fallback (a warm-up that the
  first open retries, best-effort clean-up after an update).

Fixed:
- **Duplicate code:** two copies of the date function (assistant and
  market); one, tested (leap days included), in `market`.
- **Unused dependency:** `ureq` in the `mirrorbound-cli` crate.
- **Dead code:** `planProgress` state written three times and never read;
  three CSS rules nothing used.
- **Stale comments:** the market crate said "first 60 days" (21 since the
  hold-out test); a duplicated comment in the UI.
- **One 2,100-line UI file with its riskiest parts untested.** The pure
  parts are modules now: `lib/format.js` (escaping, number formats),
  `lib/morph.js` (the in-place redraw), `lib/markdown.js` (the coach's
  answers). `node --test crates/app/ui/tests/*.test.mjs` covers escaping,
  formats and Markdown (no answer can become markup, unverified numbers
  marked, citations), and runs in CI; `tests/morph.browser.cjs` checks the
  redraw in Chromium (focus, caret, open sections, keys, selects).

## 2026-11-29: Faster, cleaner, a new mark

**Asked:** keep refining; bugs; performance and speed; clean up what looks
too much; a new logo; research clean UIs.

**Speed** (measured on a 4-thread machine, the Deadeye sample build):
- Each what-if PoB runs was 4 full passes: 2 to settle the change, 2 to
  settle the restore. When the first restore pass reproduces the original
  exactly, the build is in a state already known to be settled, so the
  confirming pass is skipped. Diagnosis 11.4 s → 9.9 s. Proven not to change
  a number: diagnosis and realistic output for four builds, byte for byte
  identical with and without it (52 KB of JSON); engine tests pass and the
  precision gate is exact.
- Opening a build again in the same session (or reloading a file that did
  not change) reuses its results: the plan shows in about 1 s instead of
  about 25 s. Keyed by the build's exact XML (SHA-256); PoB's results for a
  build are deterministic. The 8 most recent builds are kept.
- PoB's engines start while the home screen shows, so the first build no
  longer waits for their start-up (3.3 s here).
- CPUs with 12 or more threads run 6 engines instead of 4 (each holds about
  500 MB, so smaller machines keep up to 4).

**Look**, after Linear's and Raycast's: neutral surfaces told apart by small
steps of light, faint borders, one accent, no ornament. Gone: Cinzel titles,
diamonds, gilded rules and edges, gradients, inset shadows, Roman numerals,
the rune-circle loader (now a thin spinner). The game shows through its own
item art and rarity colours.

**New mark:** a gem with a plus, gold on a dark tile; app icons re-rendered
(16–32 px from a heavier version so the taskbar stays sharp).

**Bug:** a network failure while fetching an item's art was remembered as
"no art" for a week. Only poe2db saying it has none (a 404, or a page
without item art) is remembered now; failures are tried again. Test added.

## 2026-11-29: Item art on Gear upgrades; neutral colours; calmer motion

**Asked:** an icon for each item if a source exists; the colours hurt (like
Windows' Night light); some animations unwanted.

- **Item art.** Path of Building has none, and GGG's CDN does not serve PoE2
  art by path (404). poe2db.tw's item pages name each item's art (its
  `og:image`, `cdn.poe2db.tw/image/Art/2DItems/...`, the game's own file):
  a unique's own art, or a rare's base type. Gear upgrades shows it on each
  slot and Check an item on the checked item. Each item is looked up once
  (its page, then the image, a moment apart) and kept in `data/icons`; an
  item without art is remembered for a week. Only images under that path,
  WebP or PNG by their first bytes and under 512 KB, are kept; anything else
  leaves an empty frame. Checked end to end against a local stand-in for
  poe2db (this sandbox cannot reach its image host); page names and art
  paths checked against the real site (Mageblood, Kalandra's Touch,
  Sirenscale Gloves, Gold Ring, ...).
- **Neutral colours.** Warm blacks and parchment text are gone: neutral
  greys and clean white text, with gold kept for accents, rarity colours
  as in game.
- **Calmer motion.** Pages and arriving results fade in briefly; no rise,
  no staggered lists, no lifting cards, no breathing logo, no sheen on
  bars. Kept: the loader while something is calculated, the sliding page
  marker, the shimmer of what is loading.

## 2026-11-29: Accuracy pass: what each sentence claims

**Asked:** keep refining; look for bugs; it must be accurate.

Ran the coach on every sample build and read each claim against PoB's
numbers (the precision gate: 105 of 105 stats exact on PoB 0.23.1).

- **A false "already at its maximum".** The "Shore up <type> hits" step
  said a resistance was at its maximum whenever no resistance step was in
  the plan. Since small fixes stay off the plan, that could be false (chaos
  74% of 75%). It now reads PoB's finding: "Your chaos resistance is 74%,
  below its 75% maximum: Diagnosis shows what raising it is worth." Test
  added.
- **Ties named one way here and another there.** With fire and lightning
  both at 27,475, the summary said "lightning" and the step said "fire". Both
  now name every type at that value ("fire, cold and lightning"); the
  summary says "against fire, cold and lightning you survive 11,266" rather
  than an ambiguous "against 11,266 for lightning".
- **Minion damage labelled as yours.** "Your damage at 212,147 DPS" for a
  build whose own skills deal none now says "all of it from your minions"
  (or "your minions' included" when both deal damage).
- **"0 DPS" left in "How your build works"** for a build PoB gives no damage:
  now "No damage calculated" with the reason.
- Diagnosis's damage tile follows the coach's rule exactly (Full DPS only
  when above zero, else the main skill's).
- "Saved just now" meant anything under an hour; now minutes.
- The "numbers keep changing" error names stats in words ("Spirit
  Unreserved") and item lines as item lines.
- Clearing a search field with its × now always clears the list.

## 2026-11-29: The look: PoE2's panels, calm motion, and fixes found on the way

**Asked:** polish the UI; loading and other animations themed on PoE2, clean
and professional, no bloat.

- **Redraws change the page in place.** Every update used to rebuild the
  whole page, so nothing could animate and some state was lost (a "Why" you
  opened folded shut when the plan updated; progress bars jumped). The UI
  now morphs the page (a small in-place diff in `app.js`): elements that stay
  keep focus, scroll, open sections and running transitions; only what is
  new plays an entrance.
- **The look.** Warm near-blacks, parchment text and worked brass after PoE2's
  own panels; Cinzel (SIL OFL, bundled in `ui/fonts` with its licence) for
  titles only, Segoe UI for everything read. Ornament marks structure: a
  gilded rule with a diamond under each title, diamond bullets on section
  heads, a gilded top edge on the lead panel of a page. Plan steps are
  numbered as the game numbers its acts (I, II, III). Item names take their
  rarity colour on Gear upgrades and Check an item.
- **Motion, only where something arrives or is being worked out.** A rune
  circle (sweeping arc, slow ticks, an ember core) for anything being
  calculated; gold bars with a moving sheen that fill smoothly; shimmering
  outlines of the plan while it is worked out; pages and arriving results
  rise into place once; a gold marker slides to the open page; the coach's
  answer shows each check as it happens, with a pulsing caret while it
  writes; the lit lens of the logo breathes on the home screen. Everything
  stops under the system's reduced-motion setting.
- **First start** says what the app does in one line above the install.
- **Fixes found while checking each page:**
  - A build whose main skill PoB gives no damage (Elemental Storm here):
    the passive tree plan failed with "PoB reports no value for this goal";
    Damage is now unavailable there with the reason, the plan defaults to
    survival and shows no empty damage column. Diagnosis shows "Damage –
    None calculated for Elemental Storm" instead of "Combined DPS 0", and the
    coach says so instead of "0 DPS".
  - When PoB does not come back to the same numbers after trying an item
    (a Thorns build), the error was raw XML; it now names the stats that
    moved and says no result is shown rather than a possibly wrong one.
  - The README said Path of Building is a ~390 MB download; it is about
    1,100 files, ~50 MB, as the app says.

## 2026-11-29: Coach without a build; the PoB edit loop; trade league

**Asked:** keep refining; what else is limited; quality of life.

- **The coach without a build.** Ask the coach is on the home screen and in
  the side bar with no build open. It answers from PoB's game data
  (find_unique, gem_info), the market tool and the allowed sites; the four
  tools that calculate a build refuse with a message saying no build is
  open, and the conversation starts from a short "no build is open" context
  instead of the build data. PoB still runs underneath for the lookups, on
  the example build, which the tools never calculate. Checked end to end
  against a local stand-in for the API: get_stats was refused, Headhunter
  came back from PoB's data, the answer rendered.
- **Edit in PoB, see what changed.** With a build from PoB's folder open,
  the app checks the file's save time every 5 seconds and when its window
  gets focus (a file time read; focus events alone are not always sent). A
  newer save shows "Saved again in Path of Building" with Reload on every
  page. After a reload, Your build opens with "What changed since the last
  version": every shown number that changed (level and main skill too),
  before → after and the change, all PoB's. Checked: level 80 → 85 on the
  Deadeye listed Life 1,402 → 1,465 (+4.5%), Total EHP +2.4%, each max hit.
- **Trade league filled in.** Gear upgrades defaults the league to the
  challenge league trading most on the Currency Exchange (its names are the
  trade site's), with the active leagues offered as you type. It was a
  blank field that had to be typed before any search.
- **Ctrl+V on the home screen** opens a copied build code or link.

## 2026-11-29: Home screen: your builds, no code needed

**Asked:** the first screen asked for a code, as if a poe.ninja code were
required; UI meh, clarity.

- **Builds from Path of Building, without a code.** PoB2 saves every build as
  an XML file in `Documents/Path of Building (PoE2)/Builds` (or the "Build
  save path" from its options, read from its `Settings.xml`). The home screen
  lists them (subfolders included, last saved first, class, ascendancy and
  level read from each file's `<Build>` tag) and opens one with a click. The
  file is read fresh each time and never copied or changed; "Reload" in the
  side bar reads it again after an edit in PoB, and the list refreshes when
  the window gets focus. Paths are checked to stay inside the folder.
  Limitation: a portable PoB that keeps builds in its own folder is not
  found; such builds still open by code.
- **Builds opened from a code are kept** (`data/builds`, at most 12, newest
  first), so each is pasted once; they share the list, marked "from a code",
  with Remove on hover.
- **An example build** (maxroll's level 94 Snap Shaman, reproduced exactly by
  PoB 0.23.1) to see every page without a build of your own.
- **Home layout:** your builds first (search past 8), then one line for a
  code or link, then what works without a build (Market timing). Side bar:
  "Switch build" and "Reload" under the build's name instead of a link at the
  bottom; the build's file name shown above it.
- **Clearer pages:** sentence-case labels instead of upper-case micro labels;
  page intros cut to one line; the side bar split into the build's pages and
  tools; plan steps as a numbered list (title, how, PoB's number, then "Why"
  folded away, source link next to the page button).
- **Fixes found on the way:** with chaos immunity, Diagnosis showed the
  smallest max hit as "– Chaos damage" (an infinite max hit sorted first); it
  now skips immune types. A minion build whose own skills deal no damage now
  shows Minion DPS rather than "Combined DPS 0". The plan no longer lists a
  resistance fix worth under 5% on every max hit and EHP (the example build's
  "+1% chaos resistance", +4% chaos max hit, +0.2% EHP, was step 3); it stays
  on Diagnosis. Steps that send you back to PoB say "save the build and open
  it here again".

## 2026-11-29: Market timing: the day's moves, first

**Asked:** less text; only ideas that are really worth it; refine what exists.

The decision on any day of a league fits in a few lines: which currencies to
convert away from and which to keep. A card at the top of Market timing now
says exactly that for the 50 currencies traded most in a league's first week
(the ones bought and sold in bulk), six per side, most traded first, with the
tested accuracy for that set. Leaving each past league out in turn, rules on
these 50 were right 89% of the time from day 2 (against 61% for the best
naive guess), 83-84% from days 3-7 (naive 54-59%), 78% from day 10: better
than across all currencies (80%), because thinly traded items are the noisy
ones. Day 2: convert away from Exalted (-49% in Divines by day 9), Perfect
Jeweller's, Orb of Chance, Greater Exalted; keep Chaos (+70% by day 21), Omen
of Light, Omen of Whittling (and Mirror-tier items, if affordable). Also in
`mirrorbound-cli market` and the coach's `market` tool (`todaysMoves`); a test guards
the accuracy on the shipped data.

## 2026-11-29: Item pricing scrapped; clearer build-link errors

The item pricing test's first check, run on the player's PC, got HTTP 403 from
poe.ninja for its builds and economy pages: it does not serve programs, even
from a home connection. An appraiser built on poe.ninja's ladder could not
read it from the app, and GGG's ladder API is for server-side apps only, so
the idea is scrapped without the correlation test (`docs/ITEM-PRICING-TEST.md`).

Build links: when a site refuses a program (HTTP 401, 403, 429, 503) the error
now says so and tells the player to paste the site's Path of Building code
instead, rather than showing an HTTP status; a 404 says the link has no build.

## 2026-11-29: `mirrorbound-cli unique`, and the item pricing test plan

`mirrorbound-cli unique "<name>"` prints a unique's text from Path of Building's data
(roll ranges as PoB stores them; a partial name lists matches), so items can
be fed to `mirrorbound-cli item` without typing them. Checked: Adonia's Ego from PoB's
data equips on a fixture build with no unread lines.

The item pricing idea (does PoB's measured value to played builds track the
market price?) needs poe.ninja, which blocks the cloud environment, and the
player's PC does not yet offer its folder to cloud sessions. The procedure and
pass mark are fixed in `docs/ITEM-PRICING-TEST.md` before any result, to run
in a Claude Code session on the player's PC.

## 2026-11-29: Market timing, tested out of sample

**Asked:** "what else would genuinely help me get rich" (same bar: maybe = scrap).

**The test that matters.** With ~260 currencies and 4-5 leagues, some rules
agree by chance (4 of 4 coin flips agree one time in eight). So each past
league was left out in turn, the rules rebuilt from the others, and checked
against the league left out (`Profile::holdout`, also a test on the shipped
data). Week-ahead rules:

- days 2-12: right 67-85% of the time, 9-23 points above the best naive guess
  ("everything falls in Divines" or "everything rises"), every day;
- day 13: +10 points; from day 14: +2, +4, -2: noise.

Rules to day 21 from days 2-12: right 64-83% (naive 51-57%).

**Changed:** rules are given from day 2 to day 12 only (`RULE_DAYS`); after
that the page shows today's prices and says why there are no rules. The page,
`mirrorbound-cli market` and the coach's `market` tool state the tested accuracy for
the day ("rules from day 2 were right 80% of the time over the next week,
491 rules, against 58% for the best naive guess"). This also removes rules
the previous version showed from days 13-21.

**Also:** the lists sort by how much each currency trades in a league's first
week (new `traded` in the profile), so what players hold comes first;
"Biggest change" sorts by the move.

**Scrapped, with the evidence:**
- *Rules past day 21.* Days 21-120 were collected (every 12 hours, all five
  leagues). Week-ahead rules from day 30 were right 62% of the time against
  a naive 62%: no edge. The only consistent long-run fact: Mirror of
  Kalandra kept rising in Divines until day 85-110 in every league with data
  (10-52x its day-2 price); other items peaked anywhere from day 9 to 119.
- *Time-of-day pattern.* Daily swings of 2-5% exist, but at different hours
  in different leagues.

## 2026-11-28: Market timing (what to sell, hold and buy in a new league)

**Asked:** "build whatever is genuinely useful … if it's a maybe, scrap it."
The goal is wealth (mirrors) and getting better as a player, with 1.0 (a fresh
economy) on 11 December.

**Considered and scrapped:**
- *Exchange flipping / arbitrage finder.* GGG's Currency Exchange history is
  hourly and after the fact, with no order book; the apparent cross-rate
  "gaps" were other players' misclicks (a Divine sold for one Exalted), which
  cannot be acted on from hourly data.
- *Session / profit tracker.* GGG's stash API is PoE1-only
  (developer docs, Account Stashes "PoE1 only"), so profit cannot be read;
  PoE2's log format could not be verified without the game.
- *Price checks, loot values.* poe.ninja, FilterBlade and Exiled Exchange 2
  already do these well.
- *League-start build guides.* Pre-launch guides for 1.0 would be guesses.

**Kept: what prices do in a fresh league, measured.** GGG publishes an
hourly digest of every Currency Exchange trade since early access
(`web.poecdn.com/api/currency-exchange/poe2`, public, no key). From the five
past challenge leagues (Dawn of the Hunt, Rise of the Abyssal, Fate of the
Vaal, Runes of Aldur, Forbidden Rites; early access left out because its
exchange barely traded in its first days), each currency's daily
volume-weighted price in Divine Orbs over the first 21 days:

- Divine Orbs gain against basic currency for weeks in every league:
  Exalted per Divine from day 1 to day 15 went 28 → 93, 61 → 153, 70 → 407,
  46 → 134 and 62 → 475.
- Common crafting currency loses most of its Divine value: from day 2 to day
  15, Orb of Alchemy −85% (6 of 6 leagues), Greater Jeweller's Orb −88%
  (6 of 6), Artificer's −86%, Greater Exalted −90%, most runes and common
  essences −70 to −95%.
- Scarce endgame items gain: Mirror of Kalandra +631% in Divines from day 2
  to day 15 (4 of 4 leagues; Divines per Mirror on day 2 → day 21: 122 → 773,
  162 → 2,642, 236 → 4,106, 411 → 4,268), Hinekora's Lock +725%, Omen of the
  Hunt +756% (5 of 5).

A rule is shown only when at least 4 past leagues have prices on both days,
at least 80% of them agree on the direction and the median move is at least
25%; otherwise the currency has no rule.

**Built:** crate `market` (exchange client; prices from summed volumes, so a
single absurd trade counts only by its size; the shipped profile; the live
league: its start hour found by searching the history, its day, the last six
hours' prices; cached on disk). App page "Market timing", reachable without a
build: "League now" (today's prices, Exalted per Divine and the Mirror's
price against past leagues on the same day, and the rules from today) and
"League start" (any day 2 to 21, for planning; opened by itself when the
live league is past day 21, where there are no rules and the page lists
today's prices instead). The coach has a `market` tool. CLI: `mirrorbound-cli market`,
`mirrorbound-cli market --day N`, `mirrorbound-cli market-study` (measures the profile again;
names from poe2db.tw item pages, one metadata id each; uncut gems named after
their base page and level).

**Tests:** prices from volumes (pair order, a 1:1 misclick, conversion
through Exalted, too little traded), patterns (agreement, too few leagues,
clamping), the study's sampling and assembly, name parsing, challenge-league
detection. The Rust study was checked against an independent Python analysis
of the same history: the same five start hours and the same daily Exalted
per Divine. Live: Forbidden Rites found on day 85 with its start hour; the
coach's `market` tool end to end against a local API server, where the
Mirror's live price passed the number check and a made-up one was marked.

## 2026-11-20: The "Mirrorbound" folder

**Asked:** why one exe rather than a folder, with a preference for a folder
if it helps. It does: the single exe kept Path of Building (~390 MB) out of
sight in `%LOCALAPPDATA%`, and `mirrorbound-cli.exe` was a separate download.

- The release now has `Mirrorbound.zip`: a `Mirrorbound` folder with
  `mirrorbound.exe`, `mirrorbound-cli.exe` and `data/` (with a short README, so
  every unzip tool keeps the folder). A `data` folder next to the program
  makes both programs keep their data there; without one they use the
  platform directory as before, so existing single-exe installs keep working.
- First start from the folder moves an existing install from
  `%LOCALAPPDATA%\mirrorbound` into `data` (a rename: no download, no
  copy; skipped if it would cross drives, in which case the app offers to
  install).
- The updater now also updates `mirrorbound-cli.exe` when it sits next to the app:
  `version.json` carries `doctorSha256`, every download is checked before
  anything is replaced, and a failed swap restores what was already
  swapped. Older `version.json` files (no `doctorSha256`) still read.
- The coach's API key is not in the folder (Windows Credential Manager), so
  sharing or moving the folder never shares the key.

**Tests:** the install move (once, never over existing installs, never onto
itself), old and new `version.json`, swap and restore; end to end with
`mirrorbound-cli engine list` run from a folder with `data/` and a separate old
install, which moved in and was used.

## 2026-11-20: Ask the coach (an AI coach that does not guess)

**Goal (from user):** "a genuinely good AI coach that doesn't hallucinate
and is precise and accurate with info."

**Design.** Grounding is built into the structure, not asked of the model:

- *Numbers about the build* reach Claude only as PoB's output: the overview,
  diagnosis, coach brief, realistic numbers and a new `bd_build_details`
  (items with mod lines, skill groups, allocated keystones / notables /
  ascendancy passives with PoB's text). To judge a change it must call a tool
  that runs PoB: `what_if_modifiers` (lines added to Custom Modifiers, settled,
  restored), `equip_item` (the item check), `slot_values` (gear stat values),
  `get_stats` (any PoB output key, or a search over them).
- *Game facts* come from PoB's data (`find_unique`, `gem_info`: the gem's
  stats at a level in the game's own wording, via PoB's stat describer) or
  from web search / fetch limited to poe2wiki.net, poe2db.tw,
  pathofexile.com, maxroll.gg and mobalytics.gg, with citations. A gem
  that does not exist comes back "not found", never invented.
- *The number check* (`assistant::grounding`): every number in an answer is
  matched, at the precision it was written, against everything Claude was
  given (build data, tool inputs and results, the question, cited passages,
  fetched pages). Unmatched numbers are returned and marked in the app;
  the answer says when every number was found.
- The system prompt states the rules plainly (no estimates, no arithmetic
  on build numbers, no item / gem descriptions from memory, PoE2 is not PoE1,
  say "I don't know"), and how to answer (lead with the recommendation, PoB's
  before / after, the trade-off, why).

**API.** New crate `assistant`. Rust has no official Anthropic SDK, so it
calls the Messages API over HTTP (ureq) and parses the event stream itself,
keeping every content block exactly as received (thinking signatures, search
results, citations) for the next request. Claude Opus 5.5 by default
(Sonnet 5.5 selectable, about half the cost), adaptive thinking at high
effort, automatic prompt caching (the build data is cached after the first
request), server-side refusal fallback (`fallbacks: "default"`). Tool input
streams unbuffered (`eager_input_streaming`), so it is parsed strictly; a
malformed one is answered with an `INVALID_JSON` error, never run. Rate
limits and overloads are retried; a failed or stopped question is rolled
back so the conversation stays valid. Cost per answer is computed from the
reported token counts at Anthropic's list prices (checked 2026-11-20 on
the pricing page: Opus 5.5 $4 / $5 cache write / $0.20 cache read / $20
output per million tokens; Sonnet 5.5 $2 / $2.50 / $0.10 / $10; web search
$10 per 1,000).

**App.** New page "Ask the coach" (second in the nav). Setup explains the
key and billing; the key is saved in Windows Credential Manager (`keyring`),
never in a file; `ANTHROPIC_API_KEY` also works. Answers stream; the steps
("Tested in PoB: +40 to maximum Life", "Searched: …") show as they happen
and stay under "How this was checked". Sources are numbered and open in the
browser; marked numbers are highlighted. The link allow-list is now by host
(the five sites and Anthropic's console). CLI: `mirrorbound-cli ask <build> "<q>"`.

**Tests.** Unit tests for the stream parser (text, tool input split across
deltas, a cut-off input, citations, usage, errors), the number check
(precision, k/M, percentages, versions, counts), prices, request shape,
citations to numbered sources, tool schemas. PoB lookups tested against
0.23.1. End to end against a local server speaking the API's event stream:
real PoB tool calls on a fixture build, the history sent back correctly
(thinking block with signature, all tool results in one message, the bad
call as an error), a made-up "999,999" flagged while PoB's 1,641 → 1,683
passed, a follow-up question, the API unreachable, the no-key setup screen.
No paid API call was made.

## 2026-11-20: CI no longer installs WebKit on Linux

The coach commit's release did not go out: the lint job spent its whole
15 minutes downloading WebKit from Ubuntu's mirror (about 50 KB/s), the
second time today. Linux lint now covers every crate except the desktop
app, which needs no system packages; the app is linted with clippy on the
Windows runner, where it is built anyway.

## 2026-11-20: The coach: "Your build", what to do and why

**Goal (from user):** "explain to me what to do, why I need this, detailed …
like a professional player / build theorycrafter … I am honestly lost."

**Design.** An expert is trusted for two things: knowing the game's
mechanics and knowing your numbers. The app already had the numbers
exactly; it lacked the explanation and the order of operations. The coach
(`analysis::coach::brief`, `mirrorbound-cli coach`, the app's new first page "Your
build") is a pure function over the overview, the diagnosis and the
realistic numbers: no PoB calls, every number one of those results, every
mechanic explained in general terms that match public sources (linked on
each step). Game-version-dependent numbers the sources disagree on (armour
formula constant, evasion and energy shield timings) are not quoted.

**What it shows**
- Verdict: who the build is, its damage, how much of it rests on assumed
  conditions, its weakest and strongest max hit, EHP, and the first
  priority.
- What to do, in order (at most 6): PoB's own problems (they make the
  numbers wrong for the character: negative Spirit, too many skill groups,
  unmet requirements, unaffordable used skills, a non-endgame resistance
  penalty); elemental resistances to their maximum and chaos resistance one
  mod at a time, with the damage-taken ratio in plain words ("at -2% you
  take about 4 times the lightning damage you would at 75%"), how much is
  needed and where it rolls (item categories and highest roll from PoB's
  data); a weak point step when one hit type lags far behind (below 60% of
  the next); hit chance; the skill-level mod with the most reachable value
  (gain per level times the highest roll one mod can have, so "+1 to all
  skills" on amulets only does not beat "+# lightning spell skills", which
  rolls up to +7 on weapons); a reality check when assumed conditions carry
  more than 20% of the damage; then the passive tree plan and gear upgrades.
  Each step: why, how, PoB's measured result, a button to the page that
  does it, and its source.
- How your build works: damage (number, what scales it, what it depends
  on) and defence (pools, max hits, resistances, armour and evasion when
  they matter).
- What the terms mean: max hit, Total EHP, Full DPS, conditions, resistance
  penalty, Spirit.
- App: the diagnosis, then the realistic numbers run in the background after
  a build loads; the brief appears after the diagnosis and is refreshed
  when the realistic numbers arrive. The app keeps the latest results per
  build (dropped when another build loads). Links open in the browser only
  for trade searches and the cited sites (PoE2 wiki, Maxroll, Mobalytics).

**What was tested**
- Unit tests: damage-taken ratios in words, number formatting, where a stat
  rolls, choice of the skill-level mod. Analysis 19.
- `mirrorbound-cli coach` on the Spark Infernalist, Snap Shaman, Ice Shot Deadeye and
  Thorns Legionnaire; app screenshots of the page.

Sources for the mechanics: poe2wiki Resistance, Maximum Resistances, Chaos
resistance, Accuracy; Maxroll spirit guide; Mobalytics armour guide.

## 2026-11-20: Restore check: whole config elements, any attribute order

**Problem:** the diagnosis still failed now and then ("did not return to
the build's original state") on builds whose config has a multi-line
Custom Modifiers value or whose config attributes come out in another
order. Sorting config lines one by one moved the first line of a
multi-line element and left the rest; and PoB writes each element's
attributes in pairs() order too. Reproduced on e7sIg_r6915z (2 of 6 runs).

**What changed**
- Each `<ConfigSet>` is compared as its sorted set of elements, however many
  lines each spans, with attributes in name order. Every name and value must
  still match.
- Diagnosis findings for resistances and the skill-level rows now carry
  where the stat rolls on gear (`rolls_on`, from PoB's roll data per item
  category), for the coach.

**What was tested**
- Engine test: element order, attribute order and a moved multi-line value
  compare equal; a changed value (also inside the multi-line one) does not.
- e7sIg_r6915z 8 of 8 runs clean; all 13 fixtures clean.

## 2026-11-20: Icon redrawn to the user's preferred version

The user preferred a bolder generated variant: thick cream frames, straight
arms, a plain glowing amber lens inset with a dark gap, no gem. Redrawn as
clean vectors to its proportions (the generated image had soft, uneven
edges), with the small 16–32 px version and the in-app mark to match.

## 2026-11-20: New app icon: spectacles, one lens lit

**Decision (from user):** after several rounds of concepts, refine the
"spectacles with one glowing lens" mark (it passed the 16 px and
black-and-white tests best).

**What changed**
- `crates/app/icons/source/icon.svg` (48 px and up: flat bone-white frames,
  dark glass left lens, lit right lens holding a round brilliant-cut gem,
  a soft amber halo on a dark tile) and `icon-small.svg` (16–32 px: thicker
  frames, plain lit lens, no detail that turns to noise).
- `icon.ico` holds 16, 24 and 32 px from the small version and 48, 64, 128
  and 256 px from the full one (checked pixel for pixel); the PNGs are
  rendered from the same sources.
- The mark (the icon without its tile) sits beside "Mirrorbound" in the
  menu and on the start page, drawn inline so it stays sharp at any display
  scaling.

## 2026-11-20: Cleaner chrome; item-granted skills on imported characters

**From the user (screenshots of 0.1.27):** The Stars Answer still listed;
dislikes the active menu tab, the two-colour "Mirrorbound" wordmark and
the app icon.

**What changed**
- An imported character lists item-granted skills as ordinary skill
  groups, so the cost-warning check missed them. It now also reads PoB's
  skill data flag (`fromItem`/`fromTree` on the granted effect; The Stars
  Answer has `fromItem = true`).
- Menu: no gold edge on the active item; the active page has a solid
  background, hover only a faint one, so the two are easy to tell apart.
- Wordmark: one colour, one weight.
- One more skill level: the damage label is a column header, not repeated
  on every row.
- The Life tile always has a sub-line ("No energy shield").
- Icon: nine original concepts drawn as SVG (plague doctor, rod and
  serpent, gem cross, vital rune, life flask, stethoscope, tree cross,
  scalpel and sigil, pulse heart), shown to the user at 176 to 16 px;
  the chosen one replaces the current icon next.

## 2026-11-20: Restore check no longer trips on config order (user report)

**Problem (user's Blood Mage, 0.1.26):** the diagnosis stopped with "PoB
did not return to the build's original state after a what-if", listing
config inputs in a different order. PoB saves config inputs in Lua
hash-table order (`ConfigTab:Save` iterates `pairs(configSet.input)`); a
Custom Modifiers what-if adds the `customMods` key to a build that had
none, which can rehash the table and reorder the saved lines for good. No
value changed. The skill-level checks run many such what-ifs, which made
it likely; reproduced on 2 of 13 fixtures (NMF0l4yHDix9, OkpIHJAvHQ_R).

**What changed**
- The restore check's comparison form sorts runs of `<Input>` and
  `<Placeholder>` lines; every name and value must still match.
- If the diagnosis ever fails, the app says so in a sentence and that the
  rest of the app is unaffected, above PoB's message.

**What was tested**
- Engine test: config lines in a different order compare equal, a changed
  value does not.
- All 13 fixtures diagnose without a restore error (the 3 Darkness
  Enthroned builds are refused as before).

## 2026-11-20: Advice that matches how the game is played; skill levels; alignment

**From the user (on their own build):** "it's pretty rare to get 75% chaos
res … this isn't accurate or good info"; The Stars Answer warning is noise
("no one actually ever uses this … it comes with the Runic Fork", which is
valued for other reasons); some UI elements are misaligned; "do your
research".

**Research (web, 2026-11-20)**
- Chaos resistance caps at 75% like elemental resistances but is much
  harder to stack; guides treat it as a secondary target, not a cap to
  reach. (poe2wiki Chaos resistance; lootlore chaos resistance guide;
  forum thread "Prevalence of Chaos Damage vs Resistance in the Endgame".)
- The Stars Answer is a spell the Runic Fork (Runeseeker's Call quest
  reward) grants, costing 10,000 mana per cast; guides call it not useful
  in practice. (game8 "The Stars Answer"; poe2wiki Runic Fork.)

**What changed**
- Chaos resistance: the fix is one chaos resistance mod at a mid roll
  (PoB's roll data: +4% to +27%, so +16%), not the gap to 75%, with what
  that mod is worth. Elemental resistances still go to their maximum.
- Cost warnings ("You do not have enough Mana to use: …") are checked per
  skill against the build's skill groups (`Engine::skill_usage`): a skill
  the damage numbers include (main skill or Full DPS) is a problem; a gem
  the player socketed but the numbers leave out is a note; a skill only an
  item grants that the build does not use is left out (The Stars Answer).
  Duplicate names are merged. The same wording is used for warnings an
  item or an extra skill level adds: only newly affected used skills, as
  "Not enough Mana to use Spark".
- **One more skill level** (diagnosis section, CLI and app): +1 of every
  "+# to Level of all … Skills" mod in PoB's roll data, applied through
  Custom Modifiers and recalculated: what each does to damage, best first,
  with any PoB warning it adds (on the Spark Infernalist, +1 level to all
  skills is +15.7% Full DPS but would make Spark cost more mana than the
  build has). Losses are shown too.
- `bd_with_mods` also returns PoB's warnings (`Engine::with_mods_warned`).
- UI: finding labels sit on the title's baseline; links inherit their
  line's size; the diagnosis panel is "What to fix" (the page is
  Diagnosis); skill-level rows align to their first line; item-check
  changes have separate value and change columns, resistances as
  "+1 pts"; chips are rounded rectangles so wrapped node text stays tidy;
  the start page's "where to get a code" sits under the intro.

**Found, not changed**
- PoB is not consistent about item-granted skills: on the Snap Shaman, a
  saved build with "+1 to Level of all Skills" in Custom Modifiers loads at
  −10.8% DPS, while typing the same line into Custom Modifiers (what the
  app does) changes nothing. The app keeps PoB's typing path, which is what
  a player would see doing it in PoB.

**What was tested**
- Unit tests: cost warnings per skill use, new-warning wording, the chaos
  step. Analysis 16, engine 31/31, `mirrorbound-cli verify` exact on 0.23.1.
- Spark Infernalist: chaos +12% (gap, under one mod), Frost Bomb etc. as a
  note, skill levels +15.7% to +0.1%. Thorns Legionnaire: chaos +16% (one
  mod) instead of +29%.
- Screenshots of every page after the alignment fixes.

## 2026-11-20: Gear upgrades, jewels, bug fixes, clarity

**Goal (from user):** build the trade feature (league typed once, no
requests to GGG), hunt bugs and limitations, keep it clean, clear and
precise.

**What changed**
- **Gear upgrades** (`analysis::gear`, `slot_values`, `trade_url`; `mirrorbound-cli
  gear <build> [--slot S --league L --goal --max-price --currency]`; app
  page after Diagnosis). For a worn item, every trade stat that can roll in
  its slot (PoB's `Data/QueryMods.lua`, roll ranges per item category) is
  put alone, at the middle of its range, on a blank rare of the worn base
  and measured with PoB's calculator, split across the engines: what it
  adds to damage, Total EHP and smallest max hit, in percent of the
  build's current numbers. Also what the worn item adds over a blank of its
  base. The trade link (opened in the browser through Tauri's opener
  plugin, only for `https://www.pathofexile.com/trade2/search/` links; or
  copied) searches the slot's category, non-unique, not mirrored, sellers
  available now, sorted by a weighted sum of the top 20 stats for the goal
  (Damage; Survival = EHP + smallest max hit; Both). Weight = share per
  point, so the sum estimates the gain in percent. Weapons and armour keep
  to the worn base by default (base damage and defences are not mods, so
  other bases would rank wrongly); jewellery searches every base (its
  implicit is weighted). Optional price cap in exalted, divine or chaos. The
  league is typed once and remembered; the app makes no request to GGG.
- **Jewels in Check an item**: allocated passive tree jewel sockets are
  slots too ("Jewel socket 2", in tree order), equipped and restored like
  equipment.
- **Realistic numbers** calculates on the first visit (the answer is the
  page), and only offers "Update with your ticks" once ticks change.
- Start page says where to get a PoB code.

**Bugs fixed**
- An error from one page stayed on screen on the next.
- Work in progress showed its progress on whichever page was open; now on
  its own page, and other pages say what is running. Opening Gear
  upgrades during other work replaced that work's progress.
- A gear measurement finishing after another build was loaded could be
  kept for the new build (load counter now guards the cache).
- Messages written for the user by the bridge read "PoB reported an
  error: …"; they now show as written (`Error::Message`).
- "PoB's numbers never settled" dumped raw XML lines; it now says in plain
  words what happened and names what keeps changing.
- A doc comment had drifted onto the wrong function.

**Limitations removed**
- Memory: engines collect PoB's start-up garbage (about 100 MB less each),
  and the app runs at most 4 engines (peak about 1.6 GB instead of nearly
  3 GB with 8), since it runs next to the game.
- Jewels can be checked (above).

**What was tested**
- Unit tests: trade link (weights, goal, price, base filter, refusals),
  significant-digit rounding, shares ignore immunities, unsettled message.
- Engine test: a jewel in each of three allocated sockets, restored
  byte-identical. Engine tests 31/31; `mirrorbound-cli verify` exact on 0.23.1.
- Real builds: Snap Shaman Ring 1 (91 stats measured; cold resistance
  +13% EHP, 10% cooldown recovery +9.9% damage), Ice Shot Deadeye body
  armour and helmet; link length 0.7-3 KB.
- App screenshots: Diagnosis, Gear upgrades (slot grid, measured slot),
  Realistic numbers opening with results.
- Not tested here: the trade link in a browser (the trade site is not
  reachable from this environment); check it opens the intended search.

## 2026-11-19: Item check, and a layout that says what to do next

**Goal (from user):** "it must actually help, i don't want to feel lost
when using this app."

**What changed**
- **Check an item** (`analysis::item_check`, `mirrorbound-cli item <build> <file|->`,
  app page). Paste an item copied in game with Ctrl+C (or from the trade
  site). PoB reads it exactly as given (quality and rolls unchanged, unlike
  PoB's own paste, which raises quality to 20), equips it in each slot it
  fits that PoB shows for the build (not weapon swap or jewel sockets), and
  recalculates fully. Per slot: what it replaces; damage, Total EHP and
  smallest max hit before → after; every other changed stat (life, ES,
  mana, Spirit, resistances, max hits, armour, evasion, block, attributes);
  PoB warnings the item adds (an unmet requirement elsewhere, losing an
  Unset Ring's skill slot); a verdict (better, worse, trade-off, no change)
  from damage and Total EHP. Lines PoB cannot read are listed as not
  counted. Text PoB cannot read as an item gives "copy it in game with
  Ctrl+C" instead of a Lua error. CRLF from the Windows clipboard is
  normalised.
- Engine: `Engine::item_info`, `Engine::with_item`. The item is added,
  equipped, settled, then unequipped and removed; the build is checked
  byte-identical before anything else is read.
- **Layout.** Diagnosis is the landing page (exactness check, key numbers,
  findings, then a Next panel saying what each other page will show for
  this build). Navigation shows each page with its question: Diagnosis
  (what to fix first), Check an item (is it an upgrade?), Passive tree plan
  (free gains from respecs), Realistic numbers (without assumed buffs),
  Stats (every number PoB calculated). A measured fix links straight to the
  item check.

**What was tested**
- Engine test: a game-format ring is read (name, the one unreadable line,
  slots Ring 1 and Ring 2 only), equipping it changes PoB's numbers, the
  build is restored, a wrong slot and unreadable text are refused with the
  clear message. Engine tests 30/30; `mirrorbound-cli verify` exact on 0.23.1.
- Real items from another fixture build checked against the Snap Shaman:
  findings match what the items carry (chaos resistance 74% → 49% when the
  replaced ring held it; the Unset Ring's skill slot and the buckler's
  Dexterity requirement surfaced as new PoB warnings).
- App: screenshots of the Diagnosis landing page and an item check.

## 2026-11-19: Diagnosis

**Goal (from user):** start turning "your numbers" into "your problems",
genuinely useful and exact, no filler.

**What changed**
- `analysis::diagnose` and `mirrorbound-cli diagnose <build>`; in the app it runs in
  the background after a build loads and fills a Diagnosis panel at the top
  of the overview. Findings, most important first:
  - **Problems:** a resistance penalty that is not the endgame one (with
    what the endgame penalty costs: each resistance and Total EHP), and
    PoB's own warnings (unmet requirements, negative Spirit, too many gem
    groups, not enough mana): things the game would not allow, so the
    numbers include something the character cannot have.
  - **Fixes**, ranked by their largest effect: each resistance below its
    maximum (needs +N%, with that element's max hit and Total EHP before →
    after), and hit chance below 100% (the flat accuracy that reaches 100%,
    with the damage before → after).
  - **Notes:** resistance over the maximum, unreserved Spirit (only when it
    is at least the cheapest Spirit skill or support in PoB's data), spare
    weapon-set passives, mods PoB ignores.
- How fixes are measured: PoB recalculates the build with the fix typed into
  its own Custom Modifiers box (`+28% to Chaos Resistance`,
  `+15155 to Accuracy Rating`). Every line must be one PoB reads
  completely, or the analysis fails. The build is restored afterwards and
  checked byte-identical, as for every what-if.
- A fix that changes none of PoB's numbers (raising chaos resistance on a
  chaos-immune build) is not reported. A resistance that does not move when
  raised (something sets it) is reported without a gain.
- Accuracy search: quick one-pass probes in parallel rounds (doubling, then
  evenly spaced between the largest miss and the smallest hit) until the
  answer is within 1% of the least that works; then both ends are confirmed
  with full settled recalculations. If they disagree, no amount is given.
- Engine: `Engine::outputs` (PoB output values that are not saved, such as
  `MissingFireResist`), `with_mods`, `probe_mods`, `cheapest_spirit`.

**Left out on purpose**
- Mana sustain: PoB's regeneration numbers leave out leech, flasks and
  on-kill recovery, so a "you run dry" finding would be wrong for many
  builds.
- Unspent passive points: auto-level builds derive the level from the
  points spent, so it cannot be told reliably.

**What was tested**
- Unit tests: ranking, warning severity, finite-only effects, mod lines,
  the accuracy search on thresholds 1 to 25,600 (within 1%, at most 4
  rounds).
- Engine test: a Custom Modifiers what-if raises chaos resistance exactly to
  its maximum, the quick probe agrees with the settled run, the build is
  restored, an unreadable line is refused.
- All 13 fixtures: sensible findings; the 3 Darkness Enthroned builds are
  refused as before. An Act 3 penalty variant reports 75% → 56% cold and
  lightning, −15.6% EHP. A 95%-reduced-accuracy variant: hit chance 39%,
  needs +15,155 (true least, by an exact sequential search: 15,075),
  Full DPS +317.3%, identical to "hits can't be evaded" (PoB applies hit
  chance to crits too, so the gain is all hit chance). Results across 2-8
  engines: 15,082 to 15,155, all within 1%.
- Timing on this 4-core container: 6-15 s per build; 30 s for the heavy
  accuracy case (9 skills, 2.8M Full DPS).
- `mirrorbound-cli verify` still exact on 0.23.1; engine tests 29/29.
- App: screenshot with the diagnosis panel, checking state and results.

## 2026-11-19: Versions, releases and self-update

**Decision (from user):** make the repository public so the app can update
itself without credentials. (Changing visibility is done by the user on
GitHub.) Checked before: no personal data in the tree; every commit is
authored with the GitHub no-reply address.

**What changed**
- Every CI build is stamped `0.1.<run number>` and its commit
  (`MIRRORBOUND_VERSION`, `MIRRORBOUND_COMMIT`); local builds say
  `0.1.0-dev` and never offer updates. The app shows its version.
- CI `release` job: every green push to `main` publishes release
  `v0.1.<run>` marked Latest, with `mirrorbound.exe`, `mirrorbound-cli.exe` and
  `version.json` (version, commit, SHA-256 of the exe).
- `crates/app/src/update.rs`: on start, reads
  `releases/latest/download/version.json`; if its build number is higher,
  the app offers "Update and restart", downloads the exe with progress,
  checks the SHA-256, renames the running exe to `.old`, moves the new one
  in, restarts; `.old` is removed on the next start. Offline or errors: the
  check stays silent.

**What was tested**
- Unit tests: build numbers, side-file names, SHA-256 matches `sha256sum`.
- Update notice rendered with mocked data. The real update path needs a
  published release and a public repo; it runs for the first time after
  this is merged.

## 2026-11-19: Plan keeps the other side from falling (user report)

**Problem (from the user's first real run, Blood Mage):** step 1 of the
damage plan dropped Mind Over Matter for +17.3% DPS at −57.5% EHP and
−57.3% smallest max hit. The damage goal accepted any survival loss.

**What changed**
- `PlanOptions::max_other_loss` (default 0%): over the whole plan, the side
  not being optimised may not fall below its starting value by more than
  this (EHP and smallest max hit for the damage goal, damage for the
  survival goal), with 0.05% rounding slack. Applied to screened pairs
  before exact trials and to every exact trial.
- CLI `mirrorbound-cli todo --max-loss <percent|any>`; app: "Survival loss allowed:
  None · 5% · Any" (reads "Damage loss" for the survival goal).

**What was tested**
- Unit test for the guard (strict, tolerant, any, survival goal).
- Shaman fixture, 3 steps with the default: +52.8% DPS with EHP +1.0% and
  smallest max hit +1.1%. 34/34 exact; all tests pass.
- Cross-check from the user: poe.ninja's figures for their character (life,
  mana, spirit, armour, evasion, resistances, EHP, max hits) match the app.

## 2026-11-19: Faster PoB install with progress

**Problem (reported):** the app's first-start install sat for 15+ minutes
with no progress. It downloaded GitHub's archive of the whole PoB repository
(~390 MB, mostly art) before using 47 MB of it.

**What changed**
- `Install::download` fetches only the files the engine uses, from
  raw.githubusercontent.com, 8 at a time with 3 tries each: 1,005 files,
  45.5 MB, each SHA-1-checked against PoB's manifest as it arrives. Paths
  are percent-encoded (PoB has file names with spaces). The `runtime` part
  is limited to `runtime/lua` (the rest is GUI runtime).
- Progress callback (`InstallProgress`): the CLI prints files and MB; the app
  shows a determinate bar with the same.
- Leftover `.download-*.zip` files from the old installer are deleted.
- `from_archive` (offline install) shares the same finishing step.

**What was tested**
- `mirrorbound-cli engine install` from scratch: 5.5 s here, `engine verify` passes,
  precision gate exact on the new install.
- The real app's Install button under Xvfb: live progress, finished in a few
  seconds, removed a planted stale archive, then ready to analyse.

## 2026-11-19: Desktop app

**What changed**
- `crates/app` (binary `mirrorbound`): Tauri 2 desktop app. Native window
  rendered by WebView2 on Windows; plain HTML/CSS/JS interface (`ui/`, no
  framework, no Node build) that only presents what the Rust commands return.
  Commands: `engine_status`, `install_engine`, `load_build`, `realistic`,
  `plan` (progress events, cancellable), `cancel_plan`. One engine per core
  (max 8) started on the first build and kept warm.
- Screens: start (paste a code or link; install PoB if missing), Overview
  (tiles, exact-reproduction verdict, PoB warnings, stats, assumed
  conditions, fight simulated, mods not counted), Realistic numbers
  (tick-to-keep, shared with the plan), Passive tree plan (goal, steps, live
  progress, steps as Take/Drop chips with deltas, copy final PoB code).
- `crates/analysis` (new library): overview, realistic and plan logic moved
  out of the CLI, returning serialisable data with plan progress and
  cancellation. The CLI and the app share it; the CLI only prints.
- `pob`: build input (codes, links, files) and the data directory moved in
  from the CLI; `pob::PINNED_VERSION`; `Pool::install()`; `Summary` and
  `NodeRef` serialise.
- CLI: `--json` on check, realistic and todo.
- CI: Linux jobs install the WebKitGTK libraries; the Windows job uploads
  `mirrorbound.exe` and `mirrorbound-cli.exe` as the `mirrorbound-windows` artifact.

**What was tested**
- Refactor regression: CLI output unchanged on the Shaman fixture (401,771 /
  87,326 / 135,462; all 105 saved stats reproduced). 31 tests and
  `mirrorbound-cli verify` (34 exact) pass.
- The real app under Xvfb, driven by xdotool: pasting the maxroll link
  fetched the build and showed the Exact verdict; Realistic numbers and a
  5-step plan ran with live progress and matched the CLI (87,326 → 151,156).
- Interface reviewed in Chromium at 1360×860 on real `--json` data.
- Not run here: the Windows build of the app (CI builds it).

## 2026-11-19: Ranked to-do list, passive tree (`mirrorbound-cli todo`)

**What changed**
- `mirrorbound-cli todo <build> [--keep …] [--goal damage|survival] [--steps 5]
  [--max-distance 6] [--export FILE] [--jobs N]`: a step-by-step passive tree
  plan. Each step is the best point-neutral swap (take a node with its path,
  drop the same number of points), applied, then the next step searches the
  improved tree. Scored on the realistic build: the build with every
  condition not kept removed from its config (`pob::config_xml::without_inputs`).
- Per step: screen every unallocated node within `--max-distance` points and
  every allocated node with its dependents using PoB's own node calculator
  (behind its power report), split over the pool; pair the 32 best additions
  (gain per point) with the cheapest point-equal, non-overlapping removal set
  from the 24 cheapest removals; screen the pairs together; try the 8 best
  exactly (`Engine::try_tree`: DeallocNode/AllocNode as clicking in PoB, full
  recalculation, restore from PoB's undo state). A step is taken only if the
  exact result gains ≥ 0.1% on the goal, the point count is unchanged and PoB
  raises no new warning. The improved build is then reloaded fresh in a
  worker (what importing it into PoB gives) and every later engine must
  reproduce it.
- `--export` writes the final tree as a PoB code.
- Engine: persistent `pob::Pool` (long-lived engines on their own threads,
  build reloaded only when it changes, stats checked against the caller's
  expectation on every call, original state checked after every share of
  work). Replaces the per-call `Engine::map`. `realistic` uses it too.
- Restore check now compares a canonical form: PoB writes allocated nodes in
  hash-table order, so after an undo the same nodes can be listed in another
  order (`nodes`, `intNodes`, … and the tree URL). Node lists are sorted and
  tree URLs dropped; every other character, every stat included, must match.
- Removals only come from the main tree: weapon-set passives have their own
  point budgets in PoE2 (found when every early plan was rejected by PoB with
  "You have 4 Weapon set 2 passives available").

**What was tested**
- 25 engine/library tests and 8 CLI tests pass (new: a tree trial adds and
  removes what it should at equal points and restores exactly; pool results
  equal sequential ones and a wrong expectation is refused; removal pairing
  matches points exactly, never overlaps and avoids the path; node text).
- `mirrorbound-cli verify`: 34 exact, 0 failed.
- End to end on the 0.5.5 Shaman fixture: 5 steps, realistic DPS 87,326 →
  151,156 (+73.1%) with EHP +1.5% and smallest max hit +1.7%; the exported
  code, checked with `mirrorbound-cli check` in a fresh process, reproduces all 105
  saved stats exactly. With 4 conditions kept: 3 steps, 165,252 → 222,768
  (+34.8%), one step trading −1.8% EHP for +4.2% DPS, shown as such.
- Observed: on these builds PoB's fast node calculator agreed with the exact
  recalculation to two decimals for every tried pair. Not relied on; exact
  trials remain the only numbers shown.

**Limitations**
- Greedy: each step is the best swap found, not a global optimum (the tree
  optimiser is the global version). Steps are only as good as `--keep`.
- Speed: ~21 s per step on 4 cores (~10 s expected on 8), dominated by
  screening ~1,000 additions per step. Re-screening only what a step changes
  would cut this; not done yet.
- New path attribute nodes take PoB's default attribute choice.
- Not covered yet: support gems, gear, jewels, ascendancy.

## 2026-11-19: Realistic numbers (`mirrorbound-cli realistic`)

**What changed**
- `mirrorbound-cli realistic <build> [--keep TEXT]... [--jobs N]`. PoB recalculates the
  build with each assumed combat condition switched off on its own (what it is
  worth), with all of them off (the floor), and with all but the kept ones off
  (your realistic numbers). Reported for Full DPS, Combined DPS, Minion DPS,
  Total EHP and smallest max hit (with its damage type), whichever the build
  produces. Nothing is judged by Mirrorbound: the player says what they keep up.
- Condition vs scenario: Enemy Stats, Quest Rewards and the General section's
  calculation-mode lists (resistance penalty, ailment/armour/… modes) describe
  the simulated fight and stay as configured. Everything else the build sets
  and PoB considers relevant, including custom modifiers, is a condition.
- Engine: `Engine::without_config(vars)` unsets config options exactly as
  unticking/clearing them in PoB's config tab does (`input[var] = nil`, then
  `BuildModList`, then a settled recalculation). The original is restored
  lazily: anything that reads PoB state afterwards (identity, assumptions,
  unsupported mods, `ensure_original`) first recalculates the original and
  checks PoB's output is byte-identical to the original load, else errors.
- Engine pool: `Engine::map(xml, extra_workers, items, job)`. Extra engines
  load the same build, must reproduce the first engine's saved output
  exactly before taking work, and must be back in the original state at the
  end. `pob::Error` is now `Send + Sync` (Lua errors kept as text).
- CLI exits quietly on a closed pipe (`| head`) instead of panicking.
- Display: numbers from 1,000 up are shown whole (exact values: `check --all`).

**What was tested**
- 22 engine/library tests, 5 CLI tests: new ones check a config what-if
  changes DPS, that unsetting nothing equals the original exactly, that a
  fresh load agrees after what-ifs, and that parallel what-ifs equal
  sequential ones in order. `mirrorbound-cli verify`: 34 exact, 0 failed.
- Timing: a config what-if needs a full uncached recalculation (PoB wipes its
  skill cache when anything changes: ~400–570 ms vs 63 ms cached), so the
  speed comes from parallelism: 23 conditions took 59 s on one engine and
  21 s on 4 engines here (expect ~10 s on an 8-core PC), identical numbers.

**What it shows on the fixtures**
- Snap Shaman (0.5.5 forum Build of the Week): 401,771 → 87,326 Combined DPS
  (−78.3%) without conditions; "Total Resonance Count = 200" alone −32.5%,
  enemy Shocked −21.8%, Frozen −15.0%, a custom modifier −10.8%.
- Ice Shot Deadeye: 11.9M → 1.67M Full DPS (−85.9%) and Total EHP −60.1%;
  "Is the enemy Blinded?" alone is −21.9% EHP.
- Navira minion Disciple: none of its 11 conditions change minion DPS.

## 2026-11-19: Bug and limitation review

**Decisions (from user):** do not report the Darkness Enthroned bug to PoB2.
User fixtures later. Watch GGG API registration: scheduled task "GGG API
registration watch" (twice a week, read-only, push
notification).

**Bugs found and fixed**
- *Wrong numbers instead of an error for an unknown tree* (the 1.0 launch-day
  case: a 1.0 build in a 0.5-era PoB). PoB reports it only as a popup, then
  crashed later with "mainOutput is nil". The bridge now records PoB's popups
  during a load and fails with PoB's own message ("Unknown Passive Tree
  Version …").
- *PoB dev mode.* PoB treats any non-installed copy as a developer checkout,
  and dev mode auto-saves a temp build into its own folder whenever a build is
  replaced (blocked by the sandbox, which raised a popup on PoB 0.17–0.19).
  The desktop app never runs in dev mode; the bridge now turns it off after
  start-up. Dev mode touches no calculation (all uses checked).
- *Non-ASCII Windows paths.* PoB's own LuaJIT carries `pob-wide-crt.patch` so
  files open under paths like `C:\Users\Noé`; ours did not. Applied PoB's
  patch (plus a NULL fix in its non-Windows macro). See vendor/README.md.
- *Sandbox gaps.* `io.output(file)` / `io.input(file)` could open files around
  the `io.open` guard, and `package.loadlib` was reachable. Closed. Audit
  result: PoB only `loadstring`s its own tree files, so a shared build cannot
  execute code; the sandbox exists to stop side effects.
- *No timeouts* on the PoB download and on build links. Now 20 s connect /
  30 min for the archive, 30 s for links.
- *Install folder trust.* `mirrorbound-cli check --pob X` now refuses a folder whose
  manifest says another version.
- Errors no longer include Lua tracebacks; PoB's output tail is shown only
  for start-up failures.

**Added (trust, not features)**
- `check` lists the *assumptions* every number depends on: the config
  options the build sets that PoB itself considers relevant (PoB's config-tab
  visibility rules), plus the enemy type. Example from the 0.5.5 Shaman
  fixture: enemy Frozen, Ignited, Shocked 20%, Chilled 10%, Cursed, Hindered,
  Armour Broken, all at once, and custom "12% more Elemental Damage".
- `check` lists mods PoB cannot parse on equipped items and allocated jewels
  ("Not counted"). Every one of the 11 oracle builds has some, including
  Headhunter, "% increased Effect of Suffixes" jewels and Runic Ward.
- `check` warns when a build's passive tree is older than PoB's newest.

**What was tested**
- `mirrorbound-cli verify`: 34 exact, 0 failed (unchanged after all fixes).
- 20 engine and library tests (new: unknown tree version fails with PoB's
  reason; assumptions include the fixture's Frozen = yes and the enemy type;
  unparseable mods found once each; io.output and loadlib blocked) and 3 CLI
  unit tests, all passing.

**Known limitations (not fixed, by design or for later)**
- Reference platform is Windows. LuaJIT calls the C runtime for `pow`, `exp`,
  `log` and friends; on Linux that is glibc instead of the MSVC UCRT the PoB
  app uses, which could differ in the last bit. Not observed: all fixtures
  pass on both. Mirrorbound's numbers should be taken from Windows.
- About 300 MB RAM per engine (PoB's data per Lua state). A parallel pool for
  M2 must be sized by free memory, not just cores.
- PoB accuracy is not game accuracy. Mirrorbound now shows what PoB ignores
  and what it assumes, but cannot know what PoB gets wrong.
- Fixtures on the pinned PoB: still one. User builds will fix this.

## 2026-11-19: M0 precision harness (Rust)

**Decisions (from user):** Windows 11; all our code in Rust, lightweight; trade
fetch (L1) on; coach yes, but only grounded in computed numbers. No user
fixture builds yet, so public builds are used.

**What changed**
- Cargo workspace: `crates/pob` (engine library), `crates/cli` (CLI).
- `vendor/luajit-src`: LuaJIT pinned to `2460b3ff`, the commit inside PoB2
  v0.23.1's `lua51.dll` (version string `LuaJIT 2.1.1784580905`), wired in via
  `[patch.crates-io]`. `vendor/luautf8` at `d65ebfa` (PoB's submodule commit),
  linked statically and preloaded. See `vendor/README.md`.
- `crates/pob/lua/bridge.lua`: runs PoB's own `HeadlessWrapper.lua` in a
  sandbox. Relative paths resolve to PoB's src, so the process working
  directory is untouched. Writes, deletes, renames, `os.execute` and `io.popen`
  fail. `os.getenv` returns nil, which also keeps ModCache on as in the app.
  Settles by recalculating until PoB's saved output is identical twice (max 8
  passes).
- `Install`: downloads a PoB2 release archive from GitHub, keeps code and data
  only (~46 MB instead of ~400 MB), and verifies every file against PoB's
  `manifest.xml` SHA-1. Text files are hashed with CRLF endings, as PoB's
  `update_manifest.py` does.
- `StatSheet`: parses `<PlayerStat>`, `<MinionStat>` and `<FullDPSSkill>`
  regardless of attribute order. Compares as exact strings.
- CLI: `mirrorbound-cli engine install|list|verify`, `mirrorbound-cli check`, `mirrorbound-cli verify [--sweep]`.
- `fixtures/`: 13 public builds (6 classes, incl. minion, totem, attack,
  spell). 11 are oracles, 2 are quarantined with reasons.
- `.github/workflows/ci.yml`: lint, and on Windows and Linux: build, unit
  tests, PoB download and verify, engine tests, precision gate.

**What was tested**
- `mirrorbound-cli verify`: **34 exact, 0 failed**, over PoB2 0.17.1, 0.18.0, 0.19.0,
  0.20.0, 0.21.0, 0.21.1, 0.22.0, 0.23.0 and 0.23.1 (pinned: 1 fixture, the
  0.5.5 Shaman). 98 to 119 stats per build, string-identical. Engine reuse
  across builds gives identical output.
- Engine tests: sandbox blocks writes, deletes and exec and hides the
  environment; PoB files stay readable; five fresh engines give identical stats
  on two real builds (guards against LuaJIT's per-state hash seed leaking into
  results); unparseable XML is a reported error.
- 14 unit tests (code decode/encode, SHA-1 rule, manifest filtering and path
  traversal, stat diffing, links, number formatting).
- Load time per build 0.5 to 2.4 s (load and settle, release build).
- What-if cost on real builds (Lua spike, one core, PoB's own
  `GetMiscCalculator`): full recalc 69–78 ms; add one node 16–17 ms; remove one
  node 9–10 ms. On an 8-core PC that is about 500 what-ifs per second, so
  ranking every node within 5 points takes about a second, and a tree search of
  tens of thousands of evaluations takes under a minute.
- `mirrorbound-cli engine install --archive` on a `git archive` of v0.23.1 (same layout
  as GitHub's zip): installs 53 MB, verifies, and the gate passes on it. The
  download itself is blocked by this container's proxy; CI exercises it.
- CI run 1: Windows and Linux both compiled (LuaJIT and lua-utf8 under MSVC)
  and passed unit tests; install failed because PoB's manifest omits
  `src/HeadlessWrapper.lua` (PoB's `manifest.cfg` excludes it). Fixed: the
  installer takes it (and `_SimpleGraphic.def.lua` when present) from the same
  archive and records its SHA-1 in `unlisted.sha1` for `engine verify`.
- CI run 2 (commit 37f5e29): all green. On windows-latest: download from
  GitHub and SHA-1 verify of PoB2 0.23.1 and 0.21.0, 17/17 engine tests
  (sandbox, determinism), precision gate **9 exact, 0 failed** (8 builds on
  0.21.0, the Shaman on 0.23.1), engine reuse clean. `mirrorbound-cli.exe` is 4.2 MB.
  Same on ubuntu-latest.

**Findings**
- **PoB2 bug (0.22.0 up to current dev/beta):** with Darkness Enthroned ("91%
  increased effect of Socketed Augment Items"), every recalculation multiplies
  the socketed rune lines again (+95 Spirit grows to +345, +658, +1256 … +16706).
  Any recalculation in the PoB app inflates numbers the same way. Mirrorbound
  refuses such builds and shows the lines that keep changing. Not reported
  upstream yet (needs the user's OK).
- LuaJIT seeds string hashing per Lua state, so PoB's XML attribute order
  differs between engines. Values do not; compare semantically across engines.
- PoB stats must be read through PoB's own save path: some saved stats are
  nested (e.g. `MainHandAccuracy` = `output.MainHand.Accuracy`).
- Public build codes don't record which PoB version saved them; a fixture is
  only an oracle on the release(s) that reproduce it. `--sweep` finds them.

**Open questions**
- User's own builds as fixtures (exported from PoB2 0.23.1) when available.
- More fixtures on 0.23.1: only 1 so far.
- Darkness Enthroned bug: user chose not to report it.
- OAuth registration: watched by a scheduled task.

## 2026-11-19: Research phase

**What changed**
- `docs/RESEARCH.md`: research report, design, judged feature list, plan, open questions.
- `research/spikes/`: `setup_engine.sh` builds the pinned LuaJIT and lua-utf8 and clones PoB2. `bench.lua` measures calc speed. `roundtrip.lua` is the save/reload exactness check.
- Created a personal cloud environment `mirrorbound` that allows pathofexile.com, web.poecdn.com, poe.ninja, poe2db.tw, poe2scout.com, poe2wiki, pobb.in, pastebin, maxroll and raw GitHub.

**What was tested**
- PoB2 `dev` @ 601768b (v0.23.1 data, tree 0_5) runs headless under LuaJIT 2460b3ff. Distro LuaJIT 2.1 (2023) fails on `+=`.
- Speed on a trivial build: boot 2.7 s, full recalc ~20 ms, node what-if ~2.2 ms.
- Save → reload → recompute: 107/107 PlayerStat values identical, but only after letting recalculation settle. Without settling there were 12 mismatches (stale output after auto-level).
- poe.ninja PoE2 exchange overview (`type=Currency`, `type=Runes`) returns data. GGG `web.poecdn.com/api/currency-exchange/poe2` responds.

**Open questions** (see RESEARCH.md §5)
- User OS, fixture builds, L1 trade fetch opt-in, OAuth watch, coach mode.
- Real-build calc speed (needs fixtures).
- PoE2 respec gold cost source.
- Any validated source for PoE2 boss skill damage.
- poe2scout API terms.
