//! Compared with top players: reference builds of the same main skill and
//! ascendancy, pasted by the player, and every difference between theirs
//! and the player's (supports, skill gem level, passives, ascendancy, gear
//! mods, uniques) measured in the player's own build by PoB.
//!
//! What a character cannot use at its level (a gem, a mod tier, a unique)
//! is measured too but kept apart as "later", with the level it needs.
//! Mod tiers are the best one the player's level can wear (PoB's rule: an
//! item needs 80% of its highest mod's level), not the reference's tier.
//! Passive nodes are swapped point for point, so nothing needs more points
//! than the character has.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Instant;

use pob::{BuildParts, GemChange, GemGroup, ModOption, ModSwap, Pool, Summary, WornMods};
use serde::Serialize;

use crate::fixes::{
    CONDITION_CHECKED, Candidate, Change, Cost, CostTag, DamageMeasure, Fix, FixKind, MIN_SCORE,
    MISSING_RESISTS, Measured, PRISM, SCREEN_KEYS, Scale, UNCUT_SKILL, UNCUT_SPIRIT, UNCUT_SUPPORT,
    Working, group_skill, mark_conditions, measure_one, place_key, rank, resists, screened_summary,
    slot_name, warning_key, weak_hit, with_article,
};
use crate::{BuildInfo, Error, Result, conditions, inspect};

/// At most this many reference builds.
pub const MAX_REFERENCES: usize = 10;
/// Passive nodes the references have are looked for this many points away.
const TREE_DISTANCE: u32 = 8;
/// Screened changes of each kind that get a full PoB calculation.
const CONFIRM: usize = 8;
/// With this many references or more, what only one has is a one-off.
const PATTERN_FROM: usize = 3;
/// A change is "no change" in PoB when both parts move less than this (%).
const NO_CHANGE: f64 = 0.05;

#[derive(Debug, Clone, Default)]
pub struct TransplantOptions {
    /// Exchange prices in Divine Orbs per one, by exchange id.
    pub prices: BTreeMap<String, f64>,
    /// The trade league, for search links.
    pub league: Option<String>,
}

/// A reference build as read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
    /// Where it came from (the link, or "pasted code 2").
    pub source: String,
    pub ascendancy: Option<String>,
    pub level: Option<u32>,
    pub main_skill: Option<String>,
}

/// A measured difference.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upgrade {
    #[serde(flatten)]
    pub fix: Fix,
    /// How many of the compared reference builds have it.
    pub count: usize,
    /// The character level it needs (0: none).
    pub req_level: u32,
    /// For a "later" upgrade: the character level it needs, above the
    /// character's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_level: Option<u32>,
}

/// A difference many references share that PoB gives no value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unmeasured {
    pub what: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transplant {
    pub build: BuildInfo,
    /// The reference builds compared.
    pub references: Vec<Reference>,
    /// Reference builds not compared, each with why.
    pub refused: Vec<String>,
    /// Usable now, ranked like the Build page.
    pub now: Vec<Upgrade>,
    /// Usable now, but only one reference build has it.
    pub one_off: Vec<Upgrade>,
    /// Usable at a higher level.
    pub later: Vec<Upgrade>,
    /// Shared by many references, worth nothing PoB can measure.
    pub unmeasured: Vec<Unmeasured>,
    pub score_rule: String,
    pub damage_label: &'static str,
    pub screened: usize,
    pub confirmed: usize,
    pub seconds: f64,
}

/// One reference build, read.
struct Read {
    source: String,
    ascendancy: Option<String>,
    level: Option<u32>,
    main_skill: Option<String>,
    parts: BuildParts,
    groups: Vec<GemGroup>,
    gear: Vec<WornMods>,
}

/// What the player's build is read for.
struct Mine {
    parts: BuildParts,
    groups: Vec<GemGroup>,
    gear: Vec<WornMods>,
    supports: BTreeMap<String, pob::SupportInfo>,
    warnings: Vec<String>,
    /// An elemental resistance is below its cap.
    missing_resist: bool,
}

/// A difference to measure: the change, what the page says, how many
/// references have it, and the character level it needs (0: none).
struct Diff {
    candidate: Candidate,
    count: usize,
    req_level: u32,
}

/// Slots that hold the same kind of item count as one.
fn slot_key(slot: &str) -> &str {
    if slot.starts_with("Ring") {
        "Ring"
    } else {
        slot
    }
}

fn same(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.trim().eq_ignore_ascii_case(b.trim()),
        _ => false,
    }
}

fn main_group(groups: &[GemGroup]) -> Option<&GemGroup> {
    groups.iter().find(|g| g.main && !g.source)
}

/// Compares the build with reference builds (build XML, with where each
/// came from) and measures every difference in the build.
pub fn transplant(
    pool: &Pool,
    xml: &str,
    references: &[(String, String)],
    options: &TransplantOptions,
    progress: &dyn Fn(&'static str),
) -> Result<Transplant> {
    let started = Instant::now();
    if references.is_empty() {
        return Err(Error::Analysis(
            "Paste at least one reference build to compare with.".into(),
        ));
    }
    if references.len() > MAX_REFERENCES {
        return Err(Error::Analysis(format!(
            "At most {MAX_REFERENCES} reference builds; {} were given.",
            references.len()
        )));
    }
    progress("Loading your build");
    let original = inspect(pool, xml)?;
    let pob_version = pool.install().version().to_string();
    let build = BuildInfo::new(&original.id, &pob_version);
    let level = original.id.level.unwrap_or(1);
    let before = Summary::from_stats(&original.stats);

    let mine = pool
        .map(
            &original.xml,
            Some(&original.stats),
            vec![()],
            move |e, ()| {
                let groups = e.gem_groups()?;
                let ids: BTreeSet<String> = groups
                    .iter()
                    .flat_map(|g| g.supportable.iter().cloned())
                    .chain(
                        groups
                            .iter()
                            .flat_map(|g| g.gems.iter().filter_map(|x| x.id.clone())),
                    )
                    .collect();
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                Ok(Mine {
                    parts: e.build_parts()?,
                    gear: e.gear_mods_at(level)?,
                    supports: e.support_info(&ids)?,
                    warnings: e.warnings()?,
                    missing_resist: e.outputs(&MISSING_RESISTS)?.values().any(|v| *v > 0.0),
                    groups,
                })
            },
        )?
        .pop()
        .expect("one item in, one out");
    let Some(my_main) = main_group(&mine.groups) else {
        return Err(Error::Analysis(
            "Your build has no main skill group set in Path of Building, so there is nothing to compare.".into(),
        ));
    };

    // Read each reference and keep the ones with the same main skill and
    // ascendancy.
    progress("Reading the reference builds");
    // All read at once, one per engine; when one will not load, each is
    // read alone to say which.
    let xmls: Vec<String> = references.iter().map(|(_, x)| x.clone()).collect();
    let read = |e: &pob::Engine| {
        Ok((
            e.identity()?,
            e.build_parts()?,
            e.gem_groups()?,
            e.gear_mods()?,
        ))
    };
    let mut refused = Vec::new();
    let loaded: Vec<Option<_>> = match pool.map_builds(&xmls, read) {
        Ok(all) => all.into_iter().map(Some).collect(),
        Err(_) => references
            .iter()
            .map(
                |(source, xml)| match pool.map_builds(std::slice::from_ref(xml), read) {
                    Ok(mut one) => one.pop(),
                    Err(e) => {
                        refused.push(format!(
                            "{source}: Path of Building could not load it ({e})."
                        ));
                        None
                    }
                },
            )
            .collect(),
    };
    let mut refs: Vec<Read> = Vec::new();
    for ((source, _), r) in references.iter().zip(loaded) {
        let Some((id, parts, groups, gear)) = r else {
            continue;
        };
        let skill_ok = same(id.main_skill.as_deref(), build.main_skill.as_deref());
        let asc_ok = same(id.ascendancy.as_deref(), build.ascendancy.as_deref());
        if !skill_ok || !asc_ok {
            let theirs = format!(
                "{} with {}",
                id.ascendancy.as_deref().unwrap_or("no ascendancy"),
                id.main_skill.as_deref().unwrap_or("no main skill")
            );
            let yours = format!(
                "{} with {}",
                build.ascendancy.as_deref().unwrap_or("no ascendancy"),
                build.main_skill.as_deref().unwrap_or("no main skill")
            );
            refused.push(format!(
                "{source}: not compared. It is {theirs}; yours is {yours}. Its differences would come from another build, not from doing yours better."
            ));
            continue;
        }
        refs.push(Read {
            source: source.clone(),
            ascendancy: id.ascendancy,
            level: id.level,
            main_skill: id.main_skill,
            parts,
            groups,
            gear,
        });
    }
    if refs.is_empty() {
        return Err(Error::Analysis(format!(
            "None of the reference builds can be compared with yours.\n{}",
            refused.join("\n")
        )));
    }
    let of = refs.len();

    // Defence counts double where the Build page counts it double: a
    // resistance below its cap, or one damage type hitting far harder.
    let defence_double = mine.missing_resist || weak_hit(&original.stats).is_some();
    let scale = Scale {
        damage: if before.combined_dps + before.minion_dps > 0.0 {
            DamageMeasure::Combined
        } else {
            DamageMeasure::Hit
        },
        defence_weight: if defence_double { 2.0 } else { 1.0 },
    };
    let cond = conditions(&original.assumptions);
    let assumed: Vec<String> = cond.iter().map(|c| c.label.clone()).collect();
    let mut screened = 0;
    let mut diffs: Vec<Diff> = Vec::new();

    // Supports and the main skill gem's level.
    progress("Trying their support gems");
    let (support_diffs, n) = support_diffs(
        pool, &original, my_main, &mine, &refs, &scale, &before, options,
    )?;
    screened += n;
    diffs.extend(support_diffs);
    diffs.extend(gem_level_diffs(my_main, &refs, level, options));

    // Passive nodes and ascendancy.
    progress("Trying their passives");
    let (tree, n) = tree_diffs(pool, &original, &mine, &refs, &scale)?;
    screened += n;
    diffs.extend(tree);
    diffs.extend(ascendancy_diffs(&mine, &refs));

    // Gear mods and uniques.
    progress("Trying their gear");
    let (gear, n) = gear_diffs(
        pool, &original, &mine, &refs, level, &scale, &before, options,
    )?;
    screened += n;
    diffs.extend(gear);
    diffs.extend(unique_diffs(pool, &original, &mine, &refs, options)?);

    // Every difference measured by PoB's full calculation.
    progress("Measuring the differences in your build");
    let jobs: Vec<Change> = diffs.iter().map(|d| d.candidate.change.clone()).collect();
    let measured: Vec<Option<Measured>> =
        pool.map(&original.xml, Some(&original.stats), jobs, measure_one)?;
    let confirmed = measured.iter().filter(|m| m.is_some()).count();

    let known: BTreeSet<String> = mine.warnings.iter().map(|w| warning_key(w)).collect();
    let start_resists = resists(&original.stats);
    let caps: [f64; 3] = ["Fire", "Cold", "Lightning"].map(|e| {
        original
            .stats
            .player(&format!("{e}ResistMax"))
            .unwrap_or(75.0)
    });
    let mut upgrades: Vec<Upgrade> = Vec::new();
    let mut unmeasured: Vec<Unmeasured> = Vec::new();
    let popular = (of / 2).max(2);
    for (d, m) in diffs.iter().zip(&measured) {
        let Some(m) = m else { continue };
        let c = &d.candidate;
        // A change PoB warns about (an unmet requirement, not enough mana)
        // cannot be used as it is.
        if m.warnings.iter().any(|w| !known.contains(&warning_key(w))) {
            continue;
        }
        // Nor one that takes a capped elemental resistance below the cap.
        if (0..3).any(|i| start_resists[i] >= caps[i] && m.resists[i] < caps[i]) {
            continue;
        }
        let (dmg, def) = scale.parts(&before, &m.summary);
        let score = scale.score(&before, &m.summary);
        if score < MIN_SCORE {
            if dmg.abs() < NO_CHANGE && def.abs() < NO_CHANGE && d.count >= popular {
                unmeasured.push(Unmeasured {
                    what: c.action.clone(),
                    count: d.count,
                });
            }
            continue;
        }
        upgrades.push(Upgrade {
            fix: Fix {
                kind: c.kind,
                action: c.action.clone(),
                place: c.place.clone(),
                lose: c.lose.clone(),
                cost: c.cost.clone(),
                damage_pct: dmg,
                defence_pct: def,
                score,
                depends: None,
                score_without: None,
                resolves: None,
                caution: None,
                problem: None,
                trade_url: c.trade_url.clone(),
                also: Vec::new(),
                choices: Vec::new(),
                working: Working {
                    change: c.change_text.clone(),
                    before,
                    after: m.summary,
                    pob_version: pob_version.clone(),
                    assumed: assumed.clone(),
                },
            },
            count: d.count,
            req_level: d.req_level,
            needs_level: (d.req_level > level).then_some(d.req_level),
        });
    }

    // One per place (two changes to one socket, node set or slot cannot
    // both be done) and one per thing gained (the same mod in either ring
    // slot), best first; now and later apart.
    upgrades.sort_by(|a, b| b.fix.score.total_cmp(&a.fix.score));
    let mut seen = BTreeSet::new();
    upgrades.retain(|u| {
        let later = u.needs_level.is_some();
        let place = format!("{later} place {}", place_key(&u.fix));
        let gain = format!("{later} {:?} gain {}", u.fix.kind, u.fix.gain_key());
        if seen.contains(&place) || seen.contains(&gain) {
            return false;
        }
        seen.insert(place);
        seen.insert(gain);
        true
    });

    // Ranked like the Build page, with combat conditions checked for the
    // ones shown first.
    let key = |f: &Fix| (f.working.change.clone(), f.action.clone());
    let mut meta: BTreeMap<(String, String), (usize, u32, Option<u32>)> = BTreeMap::new();
    let mut fixes: Vec<Fix> = Vec::new();
    for u in upgrades {
        meta.insert(key(&u.fix), (u.count, u.req_level, u.needs_level));
        fixes.push(u.fix);
    }
    rank(&mut fixes);
    if !cond.is_empty() && !fixes.is_empty() {
        progress("Checking combat conditions");
        let shown = fixes.len().min(CONDITION_CHECKED);
        let candidates: Vec<Candidate> = diffs.iter().map(|d| d.candidate.clone()).collect();
        mark_conditions(
            pool,
            &original.xml,
            &cond,
            &mut fixes[..shown],
            &candidates,
            &scale,
        )?;
        rank(&mut fixes);
    }
    let mut now = Vec::new();
    let mut one_off = Vec::new();
    let mut later = Vec::new();
    for fix in fixes {
        let (count, req_level, needs_level) = meta[&key(&fix)];
        let u = Upgrade {
            fix,
            count,
            req_level,
            needs_level,
        };
        if needs_level.is_some() {
            later.push(u);
        } else if of >= PATTERN_FROM && count == 1 {
            one_off.push(u);
        } else {
            now.push(u);
        }
    }
    later.sort_by_key(|u| u.needs_level);
    unmeasured.sort_by_key(|u| std::cmp::Reverse(u.count));
    let mut said = BTreeSet::new();
    unmeasured.retain(|u| said.insert(u.what.clone()));

    let score_rule = format!(
        "Score = % change in {} + {}% change in the smaller of Total EHP and smallest max hit, measured in your build{}. A change that needs PoB's combat conditions ranks by its score without them, and goes last when that is under 2.",
        match scale.damage {
            DamageMeasure::Combined => "your main skill's DPS",
            DamageMeasure::Hit => "your main skill's hit DPS",
        },
        if defence_double { "2 × " } else { "" },
        if defence_double {
            " (defence counts double: the build has a clear defensive gap)"
        } else {
            ""
        },
    );
    Ok(Transplant {
        build,
        references: refs
            .iter()
            .map(|r| Reference {
                source: r.source.clone(),
                ascendancy: r.ascendancy.clone(),
                level: r.level,
                main_skill: r.main_skill.clone(),
            })
            .collect(),
        refused,
        now,
        one_off,
        later,
        unmeasured,
        score_rule,
        damage_label: match scale.damage {
            DamageMeasure::Combined => "DPS",
            DamageMeasure::Hit => "hit DPS",
        },
        screened,
        confirmed,
        seconds: started.elapsed().as_secs_f64(),
    })
}

#[allow(clippy::too_many_arguments)]
fn candidate(
    kind: FixKind,
    change: Change,
    change_text: String,
    action: String,
    place: String,
    lose: Option<String>,
    cost: Cost,
    trade_url: Option<String>,
) -> Candidate {
    Candidate {
        kind,
        change,
        change_text,
        action,
        place,
        lose,
        cost,
        trade_url,
        required: false,
        problem: None,
    }
}

fn currency(item: String, id: &str, options: &TransplantOptions) -> Cost {
    Cost {
        tag: CostTag::Currency,
        item: Some(item),
        divines: options.prices.get(id).copied(),
    }
}

/// Supports the references socket with the main skill that the player's
/// main group lacks, each screened in every one of the player's support
/// sockets; the best socket for each is measured.
#[allow(clippy::too_many_arguments)]
fn support_diffs(
    pool: &Pool,
    original: &crate::Inspected,
    my_main: &GemGroup,
    mine: &Mine,
    refs: &[Read],
    scale: &Scale,
    before: &Summary,
    options: &TransplantOptions,
) -> Result<(Vec<Diff>, usize)> {
    let have: BTreeSet<&str> = my_main
        .gems
        .iter()
        .filter_map(|g| g.id.as_deref())
        .collect();
    let my_families: BTreeMap<&str, u32> = my_main
        .gems
        .iter()
        .filter(|g| g.support)
        .filter_map(|g| Some((g.family.as_deref()?, g.tier.unwrap_or(0))))
        .collect();
    let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for r in refs {
        let Some(g) = main_group(&r.groups) else {
            continue;
        };
        let mut seen = BTreeSet::new();
        for gem in g.gems.iter().filter(|x| x.support && x.enabled) {
            let Some(id) = gem.id.clone() else { continue };
            if have.contains(id.as_str())
                || !my_main.supportable.contains(&id)
                || !seen.insert(id.clone())
            {
                continue;
            }
            // A lower tier of a support the player already has adds nothing.
            if let Some(f) = gem.family.as_deref()
                && my_families
                    .get(f)
                    .is_some_and(|t| *t >= gem.tier.unwrap_or(0))
            {
                continue;
            }
            counts.entry(id).or_insert((0, gem.name.clone())).0 += 1;
        }
    }
    let sockets: Vec<&pob::Gem> = my_main.gems.iter().filter(|g| g.support).collect();
    if counts.is_empty() || sockets.is_empty() {
        return Ok((Vec::new(), 0));
    }
    let ids: Vec<String> = counts.keys().cloned().collect();
    let group = my_main.index;
    let jobs: Vec<usize> = sockets.iter().map(|g| g.index).collect();
    let screens = pool.map(
        &original.xml,
        Some(&original.stats),
        jobs.clone(),
        move |e, gem| {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            e.screen_gems(group, gem, &ids, SCREEN_KEYS)
        },
    )?;
    let screened = jobs.len() * counts.len();
    // Best socket per new support.
    let mut best: Vec<(f64, String, usize)> = Vec::new();
    for id in counts.keys() {
        let mut top: Option<(f64, usize)> = None;
        for (gem, screen) in jobs.iter().zip(&screens) {
            if let Some(o) = screen.get(id) {
                let s = scale.score(before, &screened_summary(o));
                if top.is_none_or(|t| s > t.0) {
                    top = Some((s, *gem));
                }
            }
        }
        if let Some((s, gem)) = top {
            best.push((s, id.clone(), gem));
        }
    }
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = Vec::new();
    for (_, id, gem) in best.into_iter().take(CONFIRM) {
        let (count, name) = counts[&id].clone();
        let old = my_main
            .gems
            .iter()
            .find(|g| g.index == gem)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        let info = mine.supports.get(&id);
        let req_level = info.map_or(0, |i| i.req_level);
        // A support socketed in a switched-off group is one the player has.
        let owned = mine
            .groups
            .iter()
            .filter(|g| !g.enabled)
            .any(|g| g.gems.iter().any(|x| x.id.as_deref() == Some(id.as_str())));
        let cost = match info.and_then(|i| i.tier).filter(|t| *t > 0) {
            _ if owned => Cost {
                tag: CostTag::Free,
                item: None,
                divines: None,
            },
            Some(tier) => currency(
                format!("Uncut Support Gem (level {tier})"),
                &format!("{UNCUT_SUPPORT}{tier}"),
                options,
            ),
            None => Cost {
                tag: CostTag::Trade,
                item: Some(name.clone()),
                divines: None,
            },
        };
        let skill = group_skill(my_main);
        out.push(Diff {
            candidate: candidate(
                FixKind::Support,
                Change::Gems(vec![GemChange::Gem {
                    group,
                    gem,
                    id: id.clone(),
                }]),
                format!("Skill group {group}, gem {gem}: {old} replaced by {name}"),
                format!("Replace {old} with {name} on {skill}"),
                format!("Skills panel, {skill}"),
                Some(old),
                cost,
                None,
            ),
            count,
            req_level,
        });
    }
    Ok((out, screened))
}

/// The main skill gem at the level the references have it: now up to what
/// the character can use, later beyond that.
fn gem_level_diffs(
    my_main: &GemGroup,
    refs: &[Read],
    level: u32,
    options: &TransplantOptions,
) -> Vec<Diff> {
    let Some(gem) = my_main
        .gems
        .iter()
        .find(|g| !g.support && g.enabled && !g.from_item)
    else {
        return Vec::new();
    };
    let Some(now) = gem.level else {
        return Vec::new();
    };
    let theirs: Vec<u32> = refs
        .iter()
        .filter_map(|r| {
            main_group(&r.groups)?
                .gems
                .iter()
                .find(|g| !g.support && g.name == gem.name)?
                .level
        })
        .collect();
    let mut out = Vec::new();
    let top = theirs.iter().copied().max().unwrap_or(0);
    if top <= now {
        return out;
    }
    let need = |l: u32| gem.level_reqs.get(l as usize - 1).copied().unwrap_or(0);
    let usable = gem.met_level.unwrap_or(now);
    let (base, kind) = if gem.persistent {
        (UNCUT_SPIRIT, "Spirit")
    } else {
        (UNCUT_SKILL, "Skill")
    };
    let mut push = |target: u32| {
        out.push(Diff {
            candidate: candidate(
                FixKind::GemLevel,
                Change::Gems(vec![GemChange::Level {
                    group: my_main.index,
                    gem: gem.index,
                    value: target,
                }]),
                format!("{} level {now} -> {target}", gem.name),
                format!("Raise {} from level {now} to {target}", gem.name),
                format!("Skills panel, {}", gem.name),
                None,
                currency(
                    format!("Uncut {kind} Gem (level {target})"),
                    &format!("{base}{target}"),
                    options,
                ),
                None,
            ),
            count: theirs.iter().filter(|l| **l >= target).count(),
            req_level: need(target),
        });
    };
    let target_now = top.min(usable);
    if target_now > now {
        push(target_now);
    }
    // Beyond what the character can use: only when the level is what holds
    // it back (an attribute shortfall is not fixed by levelling).
    if top > usable && need(top) > level {
        push(top);
    }
    let _ = PRISM;
    out
}

/// Passive nodes the references have and the player does not, each
/// allocated along its path from the player's tree, point for point in
/// place of the player's cheapest nodes.
fn tree_diffs(
    pool: &Pool,
    original: &crate::Inspected,
    mine: &Mine,
    refs: &[Read],
    scale: &Scale,
) -> Result<(Vec<Diff>, usize)> {
    let have: HashSet<u32> = mine.parts.nodes.iter().map(|n| n.id).collect();
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for r in refs {
        for n in &r.parts.nodes {
            if !have.contains(&n.id) {
                *counts.entry(n.id).or_default() += 1;
            }
        }
    }
    if counts.is_empty() {
        return Ok((Vec::new(), 0));
    }
    let ids: Vec<u32> = counts.keys().copied().collect();
    let parts = pool.size() * 2;
    let pieces = pool.map(
        &original.xml,
        Some(&original.stats),
        (0..parts).collect(),
        move |e, part| e.tree_screen_only(TREE_DISTANCE, part, parts, &ids),
    )?;
    let base = pieces.first().map(|p| p.base).unwrap_or_default();
    let adds: Vec<pob::TreeOption> = pieces.iter().flat_map(|p| p.adds.iter().cloned()).collect();
    let removes_all: Vec<pob::TreeOption> = pieces
        .iter()
        .flat_map(|p| p.removes.iter().cloned())
        .collect();
    let screened = adds.len() + removes_all.len();
    // Nodes most references keep are not refunded for theirs.
    let mut kept_by_refs: BTreeMap<u32, usize> = BTreeMap::new();
    for r in refs {
        for n in &r.parts.nodes {
            *kept_by_refs.entry(n.id).or_default() += 1;
        }
    }
    let half = refs.len().div_ceil(2);
    let mut removes: Vec<(&pob::TreeOption, f64)> = removes_all
        .iter()
        .filter(|o| o.cost > 0 && kept_by_refs.get(&o.node.id).copied().unwrap_or(0) < half)
        .map(|o| (o, -scale.score(&base, &o.screened)))
        .collect();
    removes.sort_by(|a, b| (a.1 / f64::from(a.0.cost)).total_cmp(&(b.1 / f64::from(b.0.cost))));
    removes.truncate(24);
    let mut ranked: Vec<(f64, &pob::TreeOption)> = adds
        .iter()
        .map(|o| (scale.score(&base, &o.screened), o))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut pairs: Vec<(&pob::TreeOption, Vec<&pob::TreeOption>)> = Vec::new();
    for (_, add) in ranked.into_iter().take(CONFIRM * 2) {
        let avoid: HashSet<u32> = add.nodes.iter().copied().collect();
        if let Some(set) = crate::plan::cheapest_removals(&removes, add.cost, &avoid) {
            pairs.push((add, set));
        }
    }
    let combos: Vec<(Vec<u32>, Vec<u32>)> = pairs
        .iter()
        .map(|(add, set)| {
            (
                set.iter().flat_map(|o| o.nodes.iter().copied()).collect(),
                add.nodes.clone(),
            )
        })
        .collect();
    let together = pool.map(
        &original.xml,
        Some(&original.stats),
        combos.clone(),
        |e, (remove, add)| e.tree_screen_change(&remove, &add),
    )?;
    let mut scored: Vec<(f64, usize)> = together
        .iter()
        .enumerate()
        .map(|(i, s)| (scale.score(&base, s), i))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let names = |nodes: &[&pob::TreeOption]| {
        nodes
            .iter()
            .map(|o| o.node.name.clone())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let out = scored
        .into_iter()
        .take(CONFIRM)
        .map(|(_, i)| {
            let (add, set) = &pairs[i];
            let dropped = names(set);
            Diff {
                candidate: candidate(
                    FixKind::Tree,
                    Change::Tree {
                        remove: combos[i].0.clone(),
                        add: combos[i].1.clone(),
                    },
                    format!(
                        "Passive tree: took {} ({} point{}), refunded {dropped}",
                        add.node.name,
                        add.cost,
                        if add.cost == 1 { "" } else { "s" }
                    ),
                    format!("Respec {dropped} into {}", add.node.name),
                    "Passive tree".into(),
                    Some(dropped),
                    Cost {
                        tag: CostTag::Gold,
                        item: None,
                        divines: None,
                    },
                    None,
                ),
                count: counts.get(&add.node.id).copied().unwrap_or(0),
                req_level: 0,
            }
        })
        .collect();
    Ok((out, screened))
}

/// Ascendancy notables the references have and the player does not, each
/// in place of one of the player's (same ascendancy points).
fn ascendancy_diffs(mine: &Mine, refs: &[Read]) -> Vec<Diff> {
    let notable = |n: &pob::NodeRef| n.kind == "Notable";
    let have: HashSet<u32> = mine.parts.ascendancy.iter().map(|n| n.id).collect();
    let mut counts: BTreeMap<u32, (usize, String)> = BTreeMap::new();
    for r in refs {
        for n in r
            .parts
            .ascendancy
            .iter()
            .filter(|n| notable(n) && !have.contains(&n.id))
        {
            counts.entry(n.id).or_insert((0, n.name.clone())).0 += 1;
        }
    }
    let mut out = Vec::new();
    for (id, (count, name)) in counts {
        for m in mine.parts.ascendancy.iter().filter(|n| notable(n)) {
            out.push(Diff {
                candidate: candidate(
                    FixKind::Ascendancy,
                    Change::Tree {
                        remove: vec![m.id],
                        add: vec![id],
                    },
                    format!("Ascendancy: took {name}, refunded {}", m.name),
                    format!("Respec {} into {name}", m.name),
                    "Ascendancy".into(),
                    Some(m.name.clone()),
                    Cost {
                        tag: CostTag::Gold,
                        item: None,
                        divines: None,
                    },
                    None,
                ),
                count,
                req_level: 0,
            });
        }
    }
    out
}

/// A trade search for the base with the new mods at their tier's lowest
/// roll, for items a character of `level` can wear.
fn trade_link(league: &str, base: &str, stats: &[pob::TradeStat], level: u32) -> String {
    let filters: Vec<serde_json::Value> = stats
        .iter()
        .map(|s| match s.min {
            Some(min) => serde_json::json!({ "id": s.id, "value": { "min": min } }),
            None => serde_json::json!({ "id": s.id }),
        })
        .collect();
    let query = serde_json::json!({
        "query": {
            "status": { "option": "available" },
            "type": base,
            "stats": [{ "type": "and", "filters": filters }],
            "filters": { "req_filters": { "filters": { "lvl": { "max": level } } } },
        },
        "sort": { "price": "asc" },
    });
    search_url(league, &query)
}

fn search_url(league: &str, query: &serde_json::Value) -> String {
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        crate::gear::encode(league.trim()),
        crate::gear::encode(&query.to_string())
    )
}

fn league(options: &TransplantOptions) -> Option<&str> {
    options.league.as_deref().filter(|l| !l.trim().is_empty())
}

/// Gear mods the references roll in a slot that the player's item there
/// lacks (or has at a lower tier), at the best tier the player's level can
/// wear, in a free affix slot or in place of the player's cheapest mod.
#[allow(clippy::too_many_arguments)]
fn gear_diffs(
    pool: &Pool,
    original: &crate::Inspected,
    mine: &Mine,
    refs: &[Read],
    level: u32,
    scale: &Scale,
    before: &Summary,
    options: &TransplantOptions,
) -> Result<(Vec<Diff>, usize)> {
    // Each reference's best tier (the item level it needs) of each mod group
    // in each kind of slot.
    let mut tiers: BTreeMap<(String, String), Vec<u32>> = BTreeMap::new();
    for r in refs {
        let mut best: BTreeMap<(String, String), u32> = BTreeMap::new();
        for w in &r.gear {
            for m in &w.mods {
                if let Some(g) = &m.group {
                    let t = best
                        .entry((slot_key(&w.slot).to_owned(), g.clone()))
                        .or_default();
                    *t = (*t).max(m.tier_level.unwrap_or(0));
                }
            }
        }
        for (key, t) in best {
            tiers.entry(key).or_default().push(t);
        }
    }
    let counts: BTreeMap<(String, String), usize> =
        tiers.iter().map(|(k, v)| (k.clone(), v.len())).collect();
    struct Planned {
        slot: String,
        swap: ModSwap,
        option: ModOption,
        count: usize,
        removed: Option<String>,
    }
    let mut planned: Vec<Planned> = Vec::new();
    let mut jobs: Vec<(String, Vec<ModSwap>)> = Vec::new();
    for w in &mine.gear {
        let mut swaps = Vec::new();
        let kind_count = |kind: &str| {
            w.mods
                .iter()
                .filter(|m| m.kind.as_deref() == Some(kind))
                .count()
        };
        // Removing each of the item's mods, to pick what to give up.
        for m in &w.mods {
            swaps.push(ModSwap {
                remove: m.lines.clone(),
                add: Vec::new(),
            });
        }
        jobs.push((w.slot.clone(), swaps));
        for o in &w.options {
            let Some(theirs) = tiers.get(&(slot_key(&w.slot).to_owned(), o.group.clone())) else {
                continue;
            };
            // A mod the item has is a difference only where a reference has
            // it at a higher tier.
            let count = match w
                .mods
                .iter()
                .find(|m| m.group.as_deref() == Some(o.group.as_str()))
            {
                Some(m) if o.have => theirs
                    .iter()
                    .filter(|t| **t > m.tier_level.unwrap_or(0))
                    .count(),
                _ => theirs.len(),
            };
            if count == 0 {
                continue;
            }
            // The best tier the character's level can wear, and the top tier
            // when that needs a higher level.
            let mut variants = vec![o.clone()];
            if let Some(l) = &o.later {
                variants.push((**l).clone());
            }
            for opt in variants {
                if o.have {
                    // A better tier of a mod the item has, in its place.
                    let Some(m) = w
                        .mods
                        .iter()
                        .find(|m| m.group.as_deref() == Some(o.group.as_str()))
                    else {
                        continue;
                    };
                    if m.tier_level.is_some_and(|t| t >= opt.level) {
                        continue;
                    }
                    planned.push(Planned {
                        slot: w.slot.clone(),
                        swap: ModSwap {
                            remove: m.lines.clone(),
                            add: opt.lines.clone(),
                        },
                        option: opt,
                        count,
                        removed: Some(m.text.join(" / ")),
                    });
                } else if kind_count(&opt.kind) < 3 {
                    planned.push(Planned {
                        slot: w.slot.clone(),
                        swap: ModSwap {
                            remove: Vec::new(),
                            add: opt.lines.clone(),
                        },
                        option: opt,
                        count,
                        removed: None,
                    });
                } else {
                    // Pairing with the mod to give up comes after the screen.
                    planned.push(Planned {
                        slot: w.slot.clone(),
                        swap: ModSwap {
                            remove: vec![usize::MAX],
                            add: opt.lines.clone(),
                        },
                        option: opt,
                        count,
                        removed: None,
                    });
                }
            }
        }
    }
    // Screen removals to find each item's cheapest mod of each kind to give
    // up; movement speed is never it (PoB gives it no value).
    let removal = pool.map(
        &original.xml,
        Some(&original.stats),
        jobs.clone(),
        |e, (slot, swaps)| e.screen_gear(&slot, &swaps),
    )?;
    let mut screened = jobs.iter().map(|j| j.1.len()).sum::<usize>();
    let mut cheapest: BTreeMap<(String, String), usize> = BTreeMap::new();
    for ((slot, _), results) in jobs.iter().zip(&removal) {
        let Some(w) = mine.gear.iter().find(|w| &w.slot == slot) else {
            continue;
        };
        for (i, m) in w.mods.iter().enumerate() {
            let Some(kind) = m.kind.clone() else { continue };
            if m.text.iter().any(|t| t.contains("Movement Speed")) {
                continue;
            }
            // Keep what most references roll there too.
            if m.group.as_ref().is_some_and(|g| {
                counts
                    .get(&(slot_key(slot).to_owned(), g.clone()))
                    .copied()
                    .unwrap_or(0)
                    * 2
                    > refs.len()
            }) {
                continue;
            }
            let loss = -scale.score(before, &results[i].summary);
            let key = (slot.clone(), kind);
            if cheapest
                .get(&key)
                .is_none_or(|j| loss < -scale.score(before, &results[*j].summary))
            {
                cheapest.insert(key, i);
            }
        }
    }
    planned.retain_mut(|p| {
        if p.swap.remove != [usize::MAX] {
            return true;
        }
        let Some(w) = mine.gear.iter().find(|w| w.slot == p.slot) else {
            return false;
        };
        match cheapest.get(&(p.slot.clone(), p.option.kind.clone())) {
            Some(i) => {
                p.swap.remove = w.mods[*i].lines.clone();
                p.removed = Some(w.mods[*i].text.join(" / "));
                true
            }
            None => false,
        }
    });
    // Screen every planned swap; the best per slot (now and later) are
    // measured.
    let mut by_slot: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, p) in planned.iter().enumerate() {
        by_slot.entry(p.slot.clone()).or_default().push(i);
    }
    let screen_jobs: Vec<(String, Vec<ModSwap>)> = by_slot
        .iter()
        .map(|(slot, idx)| {
            (
                slot.clone(),
                idx.iter().map(|i| planned[*i].swap.clone()).collect(),
            )
        })
        .collect();
    screened += screen_jobs.iter().map(|j| j.1.len()).sum::<usize>();
    let results = pool.map(
        &original.xml,
        Some(&original.stats),
        screen_jobs,
        |e, (slot, swaps)| e.screen_gear(&slot, &swaps),
    )?;
    let mut out = Vec::new();
    for ((slot, idx), screens) in by_slot.iter().zip(results) {
        let Some(w) = mine.gear.iter().find(|w| &w.slot == slot) else {
            continue;
        };
        let mut ranked: Vec<(f64, usize, String)> = idx
            .iter()
            .zip(&screens)
            .map(|(i, s)| (scale.score(before, &s.summary), *i, s.raw.clone()))
            .filter(|(s, _, _)| *s >= MIN_SCORE / 2.0)
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (mut now_kept, mut later_kept) = (0, 0);
        for (_, i, raw) in ranked {
            let p = &planned[i];
            let kept = if p.option.need > level {
                &mut later_kept
            } else {
                &mut now_kept
            };
            if *kept >= 3 {
                continue;
            }
            *kept += 1;
            let what = slot_name(slot);
            let added = p.option.ranges.join(", ");
            let wear = p.option.need.max(level);
            out.push(Diff {
                candidate: candidate(
                    FixKind::Gear,
                    Change::Item { slot: slot.clone(), raw },
                    match &p.removed {
                        Some(r) => format!(
                            "{slot} ({}): \"{r}\" replaced by \"{}\" (middle of its roll range; the tier needs character level {})",
                            w.base,
                            p.option.lines.join(" / "),
                            p.option.need
                        ),
                        None => format!(
                            "{slot} ({}): \"{}\" added in a free {} slot (middle of its roll range; the tier needs character level {})",
                            w.base,
                            p.option.lines.join(" / "),
                            p.option.kind.to_lowercase(),
                            p.option.need
                        ),
                    },
                    match &p.removed {
                        Some(r) => format!("Replace \"{r}\" on your {what} with {added}"),
                        None => format!(
                            "Get {} that also {} {added}",
                            with_article(&what),
                            if what.ends_with('s') { "have" } else { "has" }
                        ),
                    },
                    format!("{slot} slot"),
                    p.removed.clone(),
                    Cost { tag: CostTag::Trade, item: Some(w.base.clone()), divines: None },
                    league(options).map(|l| trade_link(l, &w.base, &p.option.trade, wear)),
                ),
                count: p.count,
                req_level: p.option.need,
            });
        }
    }
    Ok((out, screened))
}

/// Uniques the references wear that the player does not, at the middle of
/// their roll ranges (PoB's unique data, not the reference's rolls).
fn unique_diffs(
    pool: &Pool,
    original: &crate::Inspected,
    mine: &Mine,
    refs: &[Read],
    options: &TransplantOptions,
) -> Result<Vec<Diff>> {
    // name -> (count, slot key, base, level requirement)
    let mut counts: BTreeMap<String, (usize, String, String, u32)> = BTreeMap::new();
    for r in refs {
        let mut seen = BTreeSet::new();
        for it in r.parts.items.iter().filter(|i| i.rarity == "UNIQUE") {
            if seen.insert(it.name.clone()) {
                let e = counts.entry(it.name.clone()).or_insert((
                    0,
                    slot_key(&it.slot).to_owned(),
                    it.base.clone(),
                    it.req_level,
                ));
                e.0 += 1;
                e.3 = e.3.min(it.req_level);
            }
        }
    }
    let worn: BTreeSet<&str> = mine.parts.items.iter().map(|i| i.name.as_str()).collect();
    counts.retain(|name, _| !worn.contains(name.as_str()));
    if counts.is_empty() {
        return Ok(Vec::new());
    }
    // The unique's text from PoB's data.
    let names: Vec<String> = counts.keys().cloned().collect();
    let texts = pool
        .map(
            &original.xml,
            Some(&original.stats),
            vec![names],
            |e, names| {
                let mut out = BTreeMap::new();
                for n in names {
                    let found = e.find_unique(&n)?;
                    if found.get("exact").and_then(|x| x.as_bool()) == Some(true)
                        && let Some(text) = found["items"][0]["text"].as_str()
                    {
                        out.insert(n, text.to_owned());
                    }
                }
                Ok(out)
            },
        )?
        .pop()
        .unwrap_or_default();
    let mut out = Vec::new();
    for (name, (count, key, base, req)) in counts {
        let Some(text) = texts.get(&name) else {
            continue;
        };
        let slots: Vec<&str> = mine
            .parts
            .items
            .iter()
            .filter(|i| slot_key(&i.slot) == key)
            .map(|i| i.slot.as_str())
            .collect();
        for slot in slots {
            let current = mine
                .parts
                .items
                .iter()
                .find(|i| i.slot == slot)
                .map(|i| i.name.clone())
                .unwrap_or_default();
            let link = league(options).map(|l| {
                search_url(
                    l,
                    &serde_json::json!({
                        "query": { "status": { "option": "available" }, "name": name, "type": base },
                        "sort": { "price": "asc" },
                    }),
                )
            });
            out.push(Diff {
                candidate: candidate(
                    FixKind::Unique,
                    Change::Item { slot: slot.to_owned(), raw: text.clone() },
                    format!("{slot}: {current} replaced by {name} (PoB's data, middle of each roll range)"),
                    format!("Wear {name} in place of your {current}"),
                    format!("{slot} slot"),
                    Some(current),
                    Cost { tag: CostTag::Trade, item: Some(name.clone()), divines: None },
                    link,
                ),
                count,
                req_level: req,
            });
        }
    }
    Ok(out)
}
