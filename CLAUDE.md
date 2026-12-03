# Mirrorbound: working rules

## Writing in the app

- No taglines, slogans or marketing lines anywhere: not under page titles,
  not on the home screen, not in tooltips, not in the README. A page title
  stands alone.
- Labels say what a thing is. A line of detail only when it tells the
  player something they could not guess (a key, a cost, a limit).
- Icons come from Lucide (`crates/app/ui/lib/icons.js`), one stroke weight,
  drawn in the text colour. No emoji, no hand-drawn or generated icons.

## Data

- Every number is computed (Path of Building, the official API, the trade
  site, public data), never guessed or invented.
- Stay inside Grinding Gear Games' rules: no reading game memory, no
  injecting into the game, no automated input, no session cookie.

## Log

Keep `CHANGES.md` up to date, newest first.
