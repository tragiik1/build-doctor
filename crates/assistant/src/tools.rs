//! What the coach can look up or test. Every tool runs Path of Building on
//! the player's build or reads PoB's own game data; none computes a game
//! number itself. Web search and page fetches run on Anthropic's side,
//! limited to the sites below.

use std::collections::HashMap;

use pob::Pool;
use serde::Deserialize;
use serde_json::{Value, json};

/// Sites the coach may search and read: the community wiki, the game-data
/// database, the official site (patch notes, forum) and two guide sites.
pub const SITES: &[&str] = &[
    "poe2wiki.net",
    "poe2db.tw",
    "pathofexile.com",
    "maxroll.gg",
    "mobalytics.gg",
];

const MAX_LINES: usize = 12;
const MAX_STATS: usize = 24;
const SEARCH_RESULTS: usize = 60;
/// Stats per goal kept from a slot's measured values.
const SLOT_STATS: usize = 15;

/// The build the tools work on.
#[derive(Debug, Clone, Copy)]
pub struct Bench<'a> {
    pub pool: &'a Pool,
    pub xml: &'a str,
    /// Where the market tool caches exchange history.
    pub market_cache: Option<&'a std::path::Path>,
    /// Whether `xml` is the player's build. When it is not (no build is
    /// open), it only hosts PoB for the data lookups, and the tools that
    /// calculate a build refuse.
    pub player_build: bool,
}

/// The tools that calculate the player's build.
const BUILD_TOOLS: [&str; 4] = [
    "what_if_modifiers",
    "get_stats",
    "equip_item",
    "slot_values",
];

/// A tool's answer for the model.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub content: String,
    pub is_error: bool,
}

impl Outcome {
    fn ok(value: &Value) -> Self {
        Self {
            content: value.to_string(),
            is_error: false,
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            content: message.into(),
            is_error: true,
        }
    }
}

/// The tools the app runs, for the request's `tools` (streamed input; see
/// the API module).
pub fn definitions() -> Vec<Value> {
    let tools = [
        json!({
            "name": "what_if_modifiers",
            "description": "Recalculate the player's build in Path of Building with extra modifier lines added, exactly as if typed into PoB's Custom Modifiers box, and return every shown stat that changed (before, after, change, percent) plus any new PoB warnings. Use this whenever the answer depends on what a change would do: more resistance, a different notable's stats, a gear stat, more levels on gems, a buff. Write each line the way it appears on an item or passive in game, for example \"+30% to Fire Resistance\", \"25% increased Spell Damage\", \"+1 to Level of all Spell Skills\", \"+50 to maximum Life\". Several lines in one call are applied together; to compare options, make one call per option. PoB rejects lines it cannot read; reword them as game text. The build is restored afterwards.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "lines": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": MAX_LINES, "description": "Modifier lines, as written in game."},
                    "stats": {"type": "array", "items": {"type": "string"}, "maxItems": MAX_STATS, "description": "Extra PoB output stats to report (keys from get_stats), besides the shown ones."}
                },
                "required": ["lines"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_stats",
            "description": "Read numbers from Path of Building's calculation for the player's build. Pass `keys` for exact PoB output keys (for example \"FireResist\", \"MissingFireResist\", \"TotalEHP\", \"ManaUnreserved\", \"BlockChance\", \"CritMultiplier\"), or `search` to list every output whose key contains a word (for example \"Resist\", \"Ailment\", \"Leech\"). Use it for any number about the build not in the build data you were given.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "keys": {"type": "array", "items": {"type": "string"}, "maxItems": 40},
                    "search": {"type": "string", "description": "Part of a key, any case."}
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "equip_item",
            "description": "Put an item on the player's build in Path of Building, in each slot it fits, and return what changes in every slot (shown stats before and after, new warnings) and any item lines PoB cannot read. Pass the item's full text as the game copies it with Ctrl+C, or a unique's text from find_unique (PoB uses the middle of each roll range).",
            "input_schema": {
                "type": "object",
                "properties": {"item_text": {"type": "string"}},
                "required": ["item_text"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "slot_values",
            "description": "Measure, for one equipment slot, what every stat that can roll there is worth to the player's build, each at a middle roll on a blank rare of the worn base, in percent of the current damage, effective health and smallest max hit. Also says what the worn item adds over a blank one. Use it for 'what should I look for on my gloves' or 'what is my weakest slot'. Slow (it measures every stat), so ask for one slot at a time. Slot names are the `slot` fields in the build data (\"Helmet\", \"Ring 1\", \"Weapon 1\", ...).",
            "input_schema": {
                "type": "object",
                "properties": {"slot": {"type": "string"}},
                "required": ["slot"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "find_unique",
            "description": "Look up a unique item in Path of Building's game data by name: its base, requirements and every mod line with roll ranges and variants. An exact name returns the item; a partial name lists matches. Always use this before describing what a unique does; never describe one from memory.",
            "input_schema": {
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "gem_info",
            "description": "Look up a skill or support gem in Path of Building's game data by name: description, tags, attribute requirements, cost, cooldown and reservation, and what it does at a given level in the game's own wording (damage, durations, radius), plus its quality bonus. Use this before describing what a gem does; never from memory. Name matching is exact (any case); close names are listed when none matches.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "level": {"type": "integer", "minimum": 1, "maximum": 40, "description": "Gem level; its natural maximum when left out."}
                },
                "required": ["name"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "market",
            "description": "Path of Exile 2 Currency Exchange prices and timing, from GGG's public record of every exchange trade. Returns the league and which day of it it is, prices in Divine Orbs (volume-weighted over the last 6 hours of real trades; Exalted per Divine to convert), Exalted per Divine and the Mirror's price against past leagues on the same day, and for each currency what it did from this day of the five past challenge leagues on (median change in Divines, and how many leagues agree). Use it for any question about what currency or exchange items are worth, or when to sell, hold or buy them. Pass `currency` to look up items whose name contains it; leave it out for the strongest rules. `todaysMoves` is the short answer to what to do with currency today: of the 50 most traded currencies, which to convert away from and which to keep, with its own tested accuracy. Pass `day` to plan for that day of a new league instead of reading today's market. Rules exist only where past leagues agree; say so when there is none. It does not price items on the trade site.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "currency": {"type": "string", "description": "Part of a currency's name, any case, e.g. \"exalted\", \"omen of light\", \"rune\"."},
                    "league": {"type": "string", "description": "League name; the most active challenge league when left out."},
                    "day": {"type": "integer", "minimum": 1, "maximum": 21, "description": "A day of a league to plan for, without reading today's market."}
                },
                "additionalProperties": false
            }
        }),
    ];
    tools
        .into_iter()
        .map(|mut tool| {
            tool["eager_input_streaming"] = Value::Bool(true);
            tool
        })
        .collect()
}

/// Web search and page fetch, run by Anthropic, on the allowed sites only.
pub fn server_tools() -> Vec<Value> {
    vec![
        json!({
            "type": "web_search_20260209",
            "name": "web_search",
            "max_uses": 5,
            "allowed_domains": SITES,
        }),
        json!({
            "type": "web_fetch_20260209",
            "name": "web_fetch",
            "max_uses": 4,
            "allowed_domains": SITES,
            "citations": {"enabled": true},
            "max_content_tokens": 12000,
        }),
    ]
}

/// A one-line description of a tool call, for the "how this was checked"
/// list.
pub fn describe(name: &str, input: &Value) -> String {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or("").trim();
    let list = |key: &str| {
        input
            .get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default()
    };
    match name {
        "what_if_modifiers" => format!("Tested in PoB: {}", list("lines")),
        "get_stats" if !text("search").is_empty() => {
            format!("Read PoB stats matching \"{}\"", text("search"))
        }
        "get_stats" => format!("Read PoB stats: {}", list("keys")),
        "equip_item" => {
            let first = text("item_text")
                .lines()
                .find(|l| !l.trim().is_empty() && !l.contains(':'))
                .unwrap_or("an item");
            format!("Equipped in PoB: {first}")
        }
        "slot_values" => format!("Measured every stat for {}", or(text("slot"), "a slot")),
        "find_unique" => format!("Looked up {} in PoB's data", or(text("name"), "a unique")),
        "gem_info" => format!("Looked up {} in PoB's data", or(text("name"), "a gem")),
        "market" if !text("currency").is_empty() => {
            format!("Read the Currency Exchange for {}", text("currency"))
        }
        "market" => "Read the Currency Exchange".into(),
        "web_search" => format!("Searched: {}", text("query")),
        "web_fetch" => format!("Read {}", text("url")),
        other => format!("Used {other}"),
    }
}

fn or<'a>(text: &'a str, fallback: &'a str) -> &'a str {
    if text.is_empty() { fallback } else { text }
}

/// Measured slot values, kept for the conversation (they are slow).
pub type SlotCache = HashMap<String, Value>;

/// Runs one of [`definitions`]'s tools.
pub fn run(bench: Bench<'_>, cache: &mut SlotCache, name: &str, input: &Value) -> Outcome {
    if !bench.player_build && BUILD_TOOLS.contains(&name) {
        return Outcome::error(
            "No build is open, so there is nothing to calculate. Answer without the player's \
             numbers, or tell them to open their build in Build Doctor for an answer about it."
                .to_owned(),
        );
    }
    let result = match name {
        "what_if_modifiers" => parse(input).and_then(|i| what_if(bench, i)),
        "get_stats" => parse(input).and_then(|i| get_stats(bench, i)),
        "equip_item" => parse(input).and_then(|i| equip_item(bench, i)),
        "slot_values" => parse(input).and_then(|i| slot_values(bench, cache, i)),
        "find_unique" => {
            parse(input).and_then(|i: Name| lookup(bench, move |e| e.find_unique(&i.name)))
        }
        "gem_info" => {
            parse(input).and_then(|i: Gem| lookup(bench, move |e| e.gem_info(&i.name, i.level)))
        }
        "market" => parse(input).and_then(|i| market(bench, i)),
        other => Err(format!("There is no tool named {other}.")),
    };
    match result {
        Ok(value) => Outcome::ok(&value),
        Err(message) => Outcome::error(message),
    }
}

fn parse<T: for<'de> Deserialize<'de>>(input: &Value) -> Result<T, String> {
    serde_json::from_value(input.clone()).map_err(|e| format!("Invalid input: {e}"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhatIf {
    lines: Vec<String>,
    #[serde(default)]
    stats: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stats {
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    search: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    item_text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    slot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MarketQuery {
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    league: Option<String>,
    #[serde(default)]
    day: Option<usize>,
}

/// Rules listed per direction when no currency is named.
const MARKET_TOP: usize = 10;
/// Currencies listed for a name search.
const MARKET_MATCHES: usize = 15;

fn market(bench: Bench<'_>, input: MarketQuery) -> Result<Value, String> {
    let profile = ::market::Profile::bundled();
    let snapshot = match input.day {
        Some(_) => None,
        None => Some(
            ::market::Live::new(
                ::market::Exchange::new(),
                bench.market_cache.map(|p| p.to_path_buf()),
            )
            .snapshot(input.league.as_deref())
            .map_err(|e| e.to_string())?,
        ),
    };
    let view = ::market::view(profile, snapshot, input.day);
    let ex = view.exalted_per_divine;
    let entry = |id: &str, name: &str, now: Option<f64>| {
        let pattern = |p: Option<::market::Pattern>| {
            p.map(|p| {
                json!({
                    "fromDay": p.from_day, "toDay": p.to_day,
                    "medianChangeInDivines": p.median,
                    "leaguesAgreeing": p.agree, "leagues": p.leagues,
                    "rule": p.verdict,
                    "perLeague": p.changes.iter().map(|c| json!({"league": c.league, "change": c.change})).collect::<Vec<_>>(),
                })
            })
        };
        let day = view.pattern_day;
        json!({
            "name": name,
            "nowDivines": now,
            "nowExalted": now.zip(ex).map(|(d, e)| d * e),
            "nextWeek": pattern(profile.pattern(id, day, day + ::market::HORIZON)),
            "toLastDayMeasured": pattern(profile.pattern(id, day, ::market::profile::DAYS)),
        })
    };
    let now_of = |id: &str| {
        view.snapshot
            .as_ref()
            .and_then(|s| s.prices.get(id))
            .map(|p| p.divines)
    };
    let items: Vec<Value> = match input
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        Some(query) => {
            let query = query.to_lowercase();
            let mut ids: Vec<String> = profile.prices.keys().cloned().collect();
            if let Some(s) = &view.snapshot {
                ids.extend(
                    s.prices
                        .keys()
                        .filter(|id| !profile.prices.contains_key(*id))
                        .cloned(),
                );
            }
            ids.into_iter()
                .map(|id| (::market::names::name(&id).0, id))
                .filter(|(name, _)| name.to_lowercase().contains(&query))
                .take(MARKET_MATCHES)
                .map(|(name, id)| entry(&id, &name, now_of(&id)))
                .collect()
        }
        None => {
            let falls = view
                .timings
                .iter()
                .filter(|t| t.week.verdict == ::market::Verdict::Falls)
                .take(MARKET_TOP);
            let rises = view
                .timings
                .iter()
                .filter(|t| t.week.verdict == ::market::Verdict::Rises)
                .take(MARKET_TOP);
            falls
                .chain(rises)
                .map(|t| entry(&t.id, &t.name, t.now.map(|p| p.divines)))
                .collect()
        }
    };
    Ok(json!({
        "league": view.snapshot.as_ref().map(|s| &s.league),
        "dayOfLeague": view.snapshot.as_ref().map(|s| s.day),
        "patternsFromDay": view.pattern_day,
        "pastLeagues": view.history,
        "exaltedPerDivineNow": ex,
        "rulesGivenUpToDay": view.rule_days,
        "todaysMoves": view.moves.as_ref().map(|m| {
            let short = |list: &Vec<::market::Timing>| -> Vec<Value> {
                list.iter()
                    .map(|t| {
                        let p = if t.week.verdict != ::market::Verdict::Unclear { &t.week } else { t.later.as_ref().unwrap_or(&t.week) };
                        json!({"name": t.name, "medianChangeInDivines": p.median, "byDay": p.to_day, "leaguesAgreeing": p.agree, "leagues": p.leagues})
                    })
                    .collect()
            };
            json!({
                "day": m.day,
                "of": "the 50 currencies traded most in a league's first week",
                "convertAwayFrom": short(&m.sell),
                "keepOrBuy": short(&m.keep),
                "testedAccuracyOnThese": m.accuracy,
            })
        }),
        "testedAccuracy": view.accuracy,
        "gauges": view.gauges,
        "currencies": items,
        "note": "Prices are volume-weighted averages of real exchange trades. Changes are in Divine Orbs; a rule (falls/rises) is given only when at least 80% of at least 4 past leagues agree and the median move is at least 25%. Rules are given only from day 2 to day 12: tested by leaving each past league out, they were right 67-85% of the time over the next week (testedAccuracy has the figure for this day); later ones were barely better than a guess, so there are none.",
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gem {
    name: String,
    #[serde(default)]
    level: Option<u32>,
}

/// Runs `job` on one engine with the build loaded.
pub(crate) fn on_engine<T: Send + 'static>(
    bench: Bench<'_>,
    job: impl Fn(&pob::Engine) -> pob::Result<T> + Send + Sync + 'static,
) -> Result<T, String> {
    bench
        .pool
        .map(bench.xml, None, vec![()], move |engine, ()| job(engine))
        .map_err(|e| e.to_string())?
        .pop()
        .ok_or_else(|| "PoB returned nothing.".to_owned())
}

fn lookup(
    bench: Bench<'_>,
    job: impl Fn(&pob::Engine) -> pob::Result<Value> + Send + Sync + 'static,
) -> Result<Value, String> {
    on_engine(bench, job)
}

fn what_if(bench: Bench<'_>, input: WhatIf) -> Result<Value, String> {
    let lines: Vec<String> = input
        .lines
        .iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() || lines.len() > MAX_LINES {
        return Err(format!("Give between 1 and {MAX_LINES} modifier lines."));
    }
    let mut labels: Vec<(String, String)> = analysis::overview::shown_stats()
        .map(|(key, group, label)| (key.to_owned(), format!("{group}: {label}")))
        .collect();
    for key in input.stats.iter().take(MAX_STATS) {
        if !labels.iter().any(|(k, _)| k == key) {
            labels.push((key.clone(), key.clone()));
        }
    }
    let keys: Vec<String> = labels.iter().map(|(k, _)| k.clone()).collect();
    let tested = lines.clone();
    let (before, after, warned_before, warned_after) = on_engine(bench, move |engine| {
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let before = engine.outputs(&keys)?;
        let warned_before = engine.warnings()?;
        let (_, after, warned_after) = engine.with_mods_warned(&lines, &keys)?;
        Ok((before, after, warned_before, warned_after))
    })
    .map_err(|e| {
        if e.contains("cannot read the modifier") {
            format!("{e}. Write it exactly as the line reads on an item or passive in game.")
        } else {
            e
        }
    })?;
    let mut changed = Vec::new();
    let mut unchanged = Vec::new();
    for (key, label) in &labels {
        match (before.get(key), after.get(key)) {
            (Some(b), Some(a)) if (a - b).abs() > 1e-9 => changed.push(json!({
                "stat": key,
                "label": label,
                "before": b,
                "after": a,
                "change": a - b,
                "percent": analysis::pct(*b, *a),
            })),
            (Some(_), Some(_)) => unchanged.push(label.clone()),
            _ => {}
        }
    }
    let new_warnings: Vec<&String> = warned_after
        .iter()
        .filter(|w| !warned_before.contains(w))
        .collect();
    Ok(json!({
        "tested": tested,
        "changed": changed,
        "unchanged": unchanged,
        "newWarnings": new_warnings,
    }))
}

fn get_stats(bench: Bench<'_>, input: Stats) -> Result<Value, String> {
    let search = input.search.filter(|s| !s.trim().is_empty());
    if input.keys.is_empty() && search.is_none() {
        return Err("Give `keys` or `search`.".into());
    }
    let keys = input.keys;
    on_engine(bench, move |engine| {
        let mut out = json!({});
        if !keys.is_empty() {
            let wanted: Vec<&str> = keys.iter().map(String::as_str).collect();
            let values = engine.outputs(&wanted)?;
            let missing: Vec<&str> = wanted
                .iter()
                .copied()
                .filter(|k| !values.contains_key(*k))
                .collect();
            out["values"] = json!(values);
            if !missing.is_empty() {
                out["notInPoBOutput"] = json!(missing);
            }
        }
        if let Some(search) = &search {
            out["search"] = engine.output_keys(search.trim(), SEARCH_RESULTS)?;
        }
        Ok(out)
    })
}

fn equip_item(bench: Bench<'_>, input: Item) -> Result<Value, String> {
    let check =
        analysis::item_check(bench.pool, bench.xml, &input.item_text).map_err(|e| e.to_string())?;
    serde_json::to_value(check).map_err(|e| e.to_string())
}

fn slot_values(bench: Bench<'_>, cache: &mut SlotCache, input: Slot) -> Result<Value, String> {
    if let Some(found) = cache.get(&input.slot) {
        return Ok(found.clone());
    }
    let values =
        analysis::slot_values(bench.pool, bench.xml, &input.slot).map_err(|e| e.to_string())?;
    let top = |score: fn(&analysis::gear::StatWorth) -> f64| -> Vec<Value> {
        let mut stats: Vec<&analysis::gear::StatWorth> =
            values.stats.iter().filter(|s| score(s) > 0.0).collect();
        stats.sort_by(|a, b| score(b).total_cmp(&score(a)));
        stats
            .into_iter()
            .take(SLOT_STATS)
            .map(|s| {
                json!({
                    "line": s.line,
                    "implicit": s.implicit,
                    "damagePercent": s.share.damage,
                    "ehpPercent": s.share.ehp,
                    "minHitPercent": s.share.min_hit,
                })
            })
            .collect()
    };
    let out = json!({
        "slot": values.slot,
        "usesFullDps": values.uses_full_dps,
        "wornItemOverBlank": values.worn_item,
        "measuredStats": values.measured,
        "bestForDamage": top(|s| s.share.damage),
        "bestForEffectiveHealth": top(|s| s.share.ehp),
        "bestForSmallestMaxHit": top(|s| s.share.min_hit),
        "note": "Each stat alone at a middle roll on a blank rare of the worn base; percent of the build's current numbers.",
    });
    cache.insert(input.slot, out.clone());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_well_formed() {
        let tools = definitions();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "what_if_modifiers",
                "get_stats",
                "equip_item",
                "slot_values",
                "find_unique",
                "gem_info",
                "market"
            ]
        );
        for tool in &tools {
            assert_eq!(tool["eager_input_streaming"], true);
            assert_eq!(tool["input_schema"]["type"], "object");
            assert!(tool["description"].as_str().unwrap().len() > 80);
        }
        for tool in server_tools() {
            assert_eq!(
                tool["allowed_domains"].as_array().unwrap().len(),
                SITES.len()
            );
        }
    }

    #[test]
    fn describes_calls_plainly() {
        assert_eq!(
            describe(
                "what_if_modifiers",
                &json!({"lines": ["+30% to Fire Resistance", "+50 to maximum Life"]})
            ),
            "Tested in PoB: +30% to Fire Resistance; +50 to maximum Life"
        );
        assert_eq!(
            describe(
                "equip_item",
                &json!({"item_text": "Item Class: Rings\nRarity: Rare\nGale Loop\nRuby Ring\n..."})
            ),
            "Equipped in PoB: Gale Loop"
        );
        assert_eq!(
            describe("web_search", &json!({"query": "poe2 armour formula"})),
            "Searched: poe2 armour formula"
        );
        assert_eq!(
            describe("find_unique", &json!({})),
            "Looked up a unique in PoB's data"
        );
    }

    #[test]
    fn bad_input_is_an_error_for_the_model() {
        let input = json!({"lines": "not a list"});
        let parsed: Result<WhatIf, String> = parse(&input);
        assert!(parsed.err().unwrap().starts_with("Invalid input"));
        let unknown: Result<Gem, String> = parse(&json!({"name": "Snap", "lvl": 3}));
        assert!(unknown.is_err());
    }
}
