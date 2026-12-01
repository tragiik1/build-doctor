# Item pricing test (run on the player's PC)

**Outcome (2026-11-29): not run; idea scrapped.** A first check on the
player's PC (Windows PowerShell, their home connection) got HTTP 403 from
poe.ninja for both its builds and economy pages: poe.ninja does not serve
programs. A rare-item appraiser would have to read poe.ninja's builds from
inside the app on every use, which poe.ninja refuses, and getting round it
(posing as a browser) is against the site's wishes and would break without
warning. GGG's own ladder API needs a server-side app with a `service:`
scope, not a desktop tool. With no lasting data source the product cannot
exist, so the correlation test below was not worth running. Kept for the
record.

**Question.** Does Path of Building measure what an item is worth on the
market? If an item's measured value to the builds people play tracks its
price, the same measure can price rares, which have no price list. If not,
the idea is scrapped.

**Why on the player's PC.** It needs poe.ninja (ladder builds and unique
prices), which blocks the cloud environment.

**Fixed before seeing any result** (no tuning afterwards):

1. League: the current softcore challenge league on poe.ninja (PoE2).
2. Prices: every unique weapon, armour and accessory on poe.ninja's PoE2
   economy with at least 20 listings, price in Divine Orbs. Leave out
   jewels, flasks, charms and items whose variants PoB cannot choose.
3. Builds: the 15 most played ascendancy + main skill combinations on
   poe.ninja's builds, 4 characters each at level 90 or above, spread over
   the ranks; each one's Path of Building export saved to a file once.
4. Item text from PoB's data, never typed: `mirrorbound-cli unique "<name>" > item.txt`
   (PoB uses the middle of each roll range). Leave out any unique for which
   `mirrorbound-cli item` reports lines PoB cannot read.
5. For every build and unique: `mirrorbound-cli --json item <build file> item.txt`;
   keep the best slot's Full DPS and Total EHP change.
6. Per unique, decided now:
   - *demand*: share of builds where it is an upgrade (Full DPS or Total EHP
     up at least 5% without the other dropping more than 5%);
   - *gain*: the median best change among those builds;
   - *score*: demand x gain.
7. Test: Spearman rank correlation of price with demand, gain and score.
   Pass: at least 0.5 for score. 0.3 to 0.5 is a maybe and is scrapped. Below
   0.3 is scrapped.
8. Report every number: the table, the three correlations, and the uniques
   the score got most wrong.

**Rules.** No POESESSID, no trade API calls, nothing automated in game.
poe.ninja is read gently and once: everything is cached to files.
About 60 builds x 60 uniques, a few seconds each: run it in the background.
