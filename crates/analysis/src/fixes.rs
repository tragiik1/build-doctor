//! What to change on a character, in what order, and what each change
//! gives. Every fix is a real change (a support gem, a skill gem's level or
//! quality, a passive tree swap, a mod on a worn item, a skill turned off)
//! made on a copy of the build and measured by PoB's full calculation.
//! Quick screens only decide which changes are worth measuring; a change
//! without a measured before and after never becomes a fix.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use pob::{
    GemChange, GemGroup, ModOption, ModSwap, Outputs, Pool, SCREEN_OFF, Summary, SupportInfo,
    TradeStat, WornMods,
};
use serde::Serialize;

use crate::{BuildInfo, Result, conditions, inspect, pct};

/// Prefixes (and suffixes) a rare item can have.
const AFFIXES: usize = 3;
/// A fix must score at least this (percent) to be shown.
pub const MIN_SCORE: f64 = 2.0;
/// Empty affix slots on a worn rare count as a problem when filling them
/// scores at least this.
const EMPTY_SLOTS: f64 = 20.0;
/// A max hit under this share of the next lowest type is a clear weak point.
const WEAK_HIT: f64 = 0.6;
/// Screened changes confirmed per skill group, and per gear slot.
const CONFIRM_PER_GROUP: usize = 3;
const CONFIRM_PER_SLOT: usize = 2;
/// A skill group matters when switching its skill off moves the score by
/// at least this much (percent).
const RELEVANT: f64 = 0.5;
/// Gem ids per screen job, so workers share a group's candidates.
const SCREEN_CHUNK: usize = 16;
/// A fix depends on the build's combat conditions when its gain without them
/// differs by more than this share of the gain (and by more than MIN_SCORE).
const CONDITION_SHARE: f64 = 0.25;
/// Fixes checked against the build without its combat conditions.
pub(crate) const CONDITION_CHECKED: usize = 8;
/// Disabled skill groups that mark a build file as a guide.
const GUIDE_GROUPS: usize = 4;

const RESISTANCES: [&str; 3] = ["Fire", "Cold", "Lightning"];
const HIT_TYPES: [&str; 5] = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
const ATTRIBUTES: [(&str, &str); 3] = [
    ("Str", "Strength"),
    ("Dex", "Dexterity"),
    ("Int", "Intelligence"),
];

pub(crate) const SCREEN_KEYS: &[&str] = &[
    "CombinedDPS",
    "TotalDPS",
    "Minion.CombinedDPS",
    "TotalEHP",
    "PhysicalMaximumHitTaken",
    "FireMaximumHitTaken",
    "ColdMaximumHitTaken",
    "LightningMaximumHitTaken",
    "ChaosMaximumHitTaken",
];

/// A new support's screen: damage only (EHP is the slow part), defence is
/// read as unchanged until the full measure.
const DAMAGE_KEYS: &[&str] = &["CombinedDPS", "TotalDPS", "Minion.CombinedDPS"];

/// Exchange ids for what a fix costs.
pub(crate) const UNCUT_SKILL: &str = "Metadata/Items/Gems/SkillGemUncut";
pub(crate) const UNCUT_SPIRIT: &str = "Metadata/Items/Gems/ReservationGemUncut";
pub(crate) const UNCUT_SUPPORT: &str = "Metadata/Items/Gems/SupportGemUncut";
pub(crate) const PRISM: &str = "Metadata/Items/Currency/CurrencyGemQuality";

#[derive(Debug, Clone, Default)]
pub struct FixOptions {
    /// Exchange prices in Divine Orbs per one, by exchange id.
    pub prices: BTreeMap<String, f64>,
    /// The trade league, for gear search links.
    pub league: Option<String>,
    /// Also search the passive tree for a swap (slow: about a minute).
    pub tree: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fixes {
    pub build: BuildInfo,
    /// The build's biggest problem, in one sentence.
    pub problem: String,
    /// The build file looks like a guide with every option on.
    pub guide: bool,
    /// How the score is worked out, in one line.
    pub score_rule: String,
    /// What "damage" means for this build: the main skill's combined DPS
    /// or, for skills PoB gives none, its hit DPS.
    pub damage_label: &'static str,
    /// Defence counts double: the build has a clear defensive problem.
    pub defence_double: bool,
    pub before: Summary,
    /// Best first: cheapest cost tag first, highest score within a tag.
    pub fixes: Vec<Fix>,
    /// Problems no measured fix was found for, one line each.
    pub unfixed: Vec<String>,
    /// Measured changes left out because PoB warned about them.
    pub rejected: Vec<String>,
    /// Changes measured in PoB (screened, then confirmed).
    pub screened: usize,
    pub confirmed: usize,
    pub tree_searched: bool,
    pub seconds: f64,
    /// Combat conditions switched on in the build.
    pub assumed: Vec<String>,
    #[serde(skip)]
    condition_vars: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FixKind {
    Spirit,
    Attribute,
    Resistance,
    Support,
    GemLevel,
    GemQuality,
    Tree,
    Gear,
    /// An ascendancy node swapped for another.
    Ascendancy,
    /// A unique item in place of the worn one.
    Unique,
}

/// Cheapest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CostTag {
    /// Gems the character already has, or a skill turned off.
    Free,
    /// A passive respec.
    Gold,
    /// Bought on the currency exchange.
    Currency,
    /// Bought on the trade site.
    Trade,
    /// Found or crafted.
    Farm,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    pub tag: CostTag,
    /// What to buy or use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// Exchange price in Divine Orbs per one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divines: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fix {
    pub kind: FixKind,
    /// What to do.
    pub action: String,
    /// Where in the game.
    pub place: String,
    /// What comes out or is lost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lose: Option<String>,
    pub cost: Cost,
    /// Percent change in the main skill's damage.
    pub damage_pct: f64,
    /// Percent change in the smaller of Total EHP and smallest max hit.
    pub defence_pct: f64,
    pub score: f64,
    /// The build problem it fixes ("Spirit", "Strength", "Fire
    /// Resistance"): such fixes come first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Set when the gain depends on the combat conditions set in PoB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depends: Option<String>,
    /// The score without the combat conditions, when it differs: such a
    /// fix ranks by the smaller of the two.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_without: Option<f64>,
    /// For a problem fix: the stat it fixes, before and after ("Cold
    /// Resistance 55% → 75% (cap 75%)").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolves: Option<String>,
    /// Something PoB's numbers cannot tell (a keystone dropped).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trade_url: Option<String>,
    /// Other places the same change gives the same gain (within 5%).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// For a Spirit fix: every persistent skill and what dropping it costs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<SpiritChoice>,
    pub working: Working,
}

/// The measurement behind a fix.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Working {
    /// The exact change made to the build.
    pub change: String,
    pub before: Summary,
    pub after: Summary,
    pub pob_version: String,
    /// Combat conditions switched on in the build when it was measured.
    pub assumed: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpiritChoice {
    pub skill: String,
    /// Spirit freed by turning it off.
    pub spirit: f64,
    pub damage_pct: f64,
    pub defence_pct: f64,
}

/// How damage is read for the score, fixed by the build before any change.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DamageMeasure {
    Combined,
    Hit,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Scale {
    pub(crate) damage: DamageMeasure,
    pub(crate) defence_weight: f64,
}

impl Scale {
    fn damage(&self, s: &Summary) -> f64 {
        match self.damage {
            DamageMeasure::Combined => s.combined_dps + s.minion_dps,
            DamageMeasure::Hit => s.hit_dps,
        }
    }

    pub(crate) fn parts(&self, before: &Summary, after: &Summary) -> (f64, f64) {
        (
            pct(self.damage(before), self.damage(after)),
            pct(defence(before), defence(after)),
        )
    }

    pub(crate) fn score(&self, before: &Summary, after: &Summary) -> f64 {
        let (d, e) = self.parts(before, after);
        d + self.defence_weight * e
    }
}

/// The smaller of Total EHP and the smallest max hit.
fn defence(s: &Summary) -> f64 {
    s.ehp.min(s.min_hit)
}

/// A screen's outputs as a summary.
pub(crate) fn screened_summary(o: &Outputs) -> Summary {
    let get = |k: &str| o.get(k).copied().unwrap_or(0.0);
    Summary {
        full_dps: 0.0,
        combined_dps: get("CombinedDPS"),
        minion_dps: get("Minion.CombinedDPS"),
        ehp: get("TotalEHP"),
        min_hit: HIT_TYPES
            .iter()
            .filter_map(|t| o.get(&format!("{t}MaximumHitTaken")).copied())
            .reduce(f64::min)
            .unwrap_or(0.0),
        hit_dps: get("TotalDPS"),
    }
}

/// A change to measure.
#[derive(Debug, Clone)]
pub(crate) enum Change {
    Gems(Vec<GemChange>),
    Item {
        slot: String,
        raw: String,
    },
    /// Passive nodes refunded and taken, same points.
    Tree {
        remove: Vec<u32>,
        add: Vec<u32>,
    },
}

/// A change worth measuring, with what the page will say about it.
#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    pub(crate) kind: FixKind,
    pub(crate) change: Change,
    pub(crate) change_text: String,
    pub(crate) action: String,
    pub(crate) place: String,
    pub(crate) lose: Option<String>,
    pub(crate) cost: Cost,
    pub(crate) trade_url: Option<String>,
    /// Shown even under MIN_SCORE (it fixes a requirement).
    pub(crate) required: bool,
    /// The problem it fixes ("Spirit", "Strength", "Fire Resistance").
    pub(crate) problem: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Measured {
    pub(crate) summary: Summary,
    pub(crate) spirit_free: Option<f64>,
    /// PoB's warnings with the change.
    pub(crate) warnings: Vec<String>,
    /// Fire, cold and lightning resistance with the change.
    pub(crate) resists: [f64; 3],
    /// Strength, Dexterity and Intelligence with the change, and what the
    /// gems and gear need.
    pub(crate) attributes: [(f64, f64); 3],
}

pub(crate) fn resists(stats: &pob::StatSheet) -> [f64; 3] {
    RESISTANCES.map(|e| stats.player(&format!("{e}Resist")).unwrap_or(0.0))
}

/// A problem fix's stat before and after.
fn resolves(
    c: &Candidate,
    m: &Measured,
    start: &pob::StatSheet,
    caps: &[f64; 3],
) -> Option<String> {
    let problem = c.problem.as_deref()?;
    if let Some(i) = RESISTANCES
        .iter()
        .position(|e| problem == format!("{e} Resistance"))
    {
        let max = caps[i];
        return Some(format!(
            "{problem} {:.0}% → {:.0}% (cap {max:.0}%)",
            resists(start)[i],
            m.resists[i]
        ));
    }
    let i = ATTRIBUTES.iter().position(|(_, name)| *name == problem)?;
    let (now, _) = attributes(start)[i];
    let (after, need) = m.attributes[i];
    Some(format!("{problem} {now:.0} → {after:.0} (needs {need:.0})"))
}

fn attributes(stats: &pob::StatSheet) -> [(f64, f64); 3] {
    ATTRIBUTES.map(|(k, _)| {
        (
            stats.player(k).unwrap_or(0.0),
            stats.player(&format!("Req{k}")).unwrap_or(0.0),
        )
    })
}

/// A warning with its numbers taken out, so "needs 120 Strength" and
/// "needs 130 Strength" are the same warning.
pub(crate) fn warning_key(w: &str) -> String {
    w.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// What one worker reads from the build before anything is screened.
struct Read {
    groups: Vec<GemGroup>,
    gear: Vec<WornMods>,
    supports: BTreeMap<String, SupportInfo>,
    outputs: Outputs,
    warnings: Vec<String>,
}

fn read_keys() -> Vec<String> {
    let mut keys = vec!["Spirit".to_owned(), "SpiritUnreserved".to_owned()];
    for e in RESISTANCES {
        keys.push(format!("{e}Resist"));
        keys.push(format!("Missing{e}Resist"));
    }
    for (short, _) in ATTRIBUTES {
        keys.push(short.to_owned());
        keys.push(format!("Req{short}"));
    }
    keys
}

/// Finds and measures the fixes for a build.
pub fn fixes(
    pool: &Pool,
    xml: &str,
    options: &FixOptions,
    progress: &dyn Fn(&'static str),
) -> Result<Fixes> {
    let started = Instant::now();
    progress("Loading the build");
    let original = inspect(pool, xml)?;
    let pob_version = pool.install().version().to_string();
    let build = BuildInfo::new(&original.id, &pob_version);
    let before = Summary::from_stats(&original.stats);

    let keys = read_keys();
    let read = pool
        .map(
            &original.xml,
            Some(&original.stats),
            vec![()],
            move |e, ()| {
                let groups = e.gem_groups()?;
                let ids: BTreeSet<&str> = groups
                    .iter()
                    .flat_map(|g| g.supportable.iter().map(String::as_str))
                    .chain(
                        groups
                            .iter()
                            .flat_map(|g| g.gems.iter().filter_map(|x| x.id.as_deref())),
                    )
                    .collect();
                let supports = e.support_info(&ids.into_iter().collect::<Vec<_>>())?;
                let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
                Ok(Read {
                    gear: e.gear_mods()?,
                    outputs: e.outputs(&keys)?,
                    warnings: e.warnings()?,
                    groups,
                    supports,
                })
            },
        )?
        .pop()
        .expect("one item in, one out");
    let out = |k: &str| read.outputs.get(k).copied().unwrap_or(0.0);

    let conditions = conditions(&original.assumptions);
    let assumed: Vec<String> = conditions.iter().map(|c| c.label.clone()).collect();
    let spirit_free = out("SpiritUnreserved");
    let disabled = read
        .groups
        .iter()
        .filter(|g| !g.enabled && !g.source)
        .count();
    let guide = spirit_free < 0.0 || disabled >= GUIDE_GROUPS;

    // The build's problems, measured.
    let uncapped: Vec<(&str, f64, f64)> = RESISTANCES
        .iter()
        .filter_map(|e| {
            let missing = out(&format!("Missing{e}Resist"));
            (missing > 0.0).then(|| (*e, out(&format!("{e}Resist")), missing))
        })
        .collect();
    let weak_hit = weak_hit(&original.stats);
    let short: Vec<(&str, &str, f64)> = ATTRIBUTES
        .iter()
        .filter_map(|(k, name)| {
            let gap = out(&format!("Req{k}")) - out(k);
            (gap > 0.0).then_some((*k, *name, gap))
        })
        .collect();
    let mut wanted: Vec<Wanted> = short
        .iter()
        .map(|(_, name, gap)| Wanted {
            name: name.to_string(),
            with: "all Attributes",
            kind: FixKind::Attribute,
            gap: *gap,
        })
        .collect();
    wanted.extend(uncapped.iter().map(|(e, _, missing)| Wanted {
        name: format!("{e} Resistance"),
        with: "all Elemental Resistances",
        kind: FixKind::Resistance,
        gap: *missing,
    }));
    let defence_double = !uncapped.is_empty() || weak_hit.is_some();
    let scale = Scale {
        damage: if before.combined_dps + before.minion_dps > 0.0 {
            DamageMeasure::Combined
        } else {
            DamageMeasure::Hit
        },
        defence_weight: if defence_double { 2.0 } else { 1.0 },
    };
    let mut problem = problem_line(spirit_free, guide, &short, &uncapped, weak_hit);

    // Which skill groups matter: the main one, and any whose skill changes
    // the main skill's damage or the defence when it is switched off.
    progress("Trying support gems");
    let mut screened = 0;
    let probes: Vec<(usize, usize, Vec<String>)> = read
        .groups
        .iter()
        .filter(|g| g.enabled && !g.source && !g.main)
        .filter_map(|g| {
            g.gems
                .iter()
                .find(|x| !x.support && x.enabled)
                .map(|x| (g.index, x.index, vec![SCREEN_OFF.to_owned()]))
        })
        .collect();
    screened += probes.len();
    let probed = pool.map(
        &original.xml,
        Some(&original.stats),
        probes.clone(),
        |e, (g, i, ids)| {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            e.screen_gems(g, i, &ids, SCREEN_KEYS)
        },
    )?;
    // Groups granted by an item or a passive node cannot be changed.
    let mut relevant: BTreeSet<usize> = read
        .groups
        .iter()
        .filter(|g| g.main && g.enabled && !g.source)
        .map(|g| g.index)
        .collect();
    for ((g, _, _), result) in probes.iter().zip(&probed) {
        let off = result.get(SCREEN_OFF).map(screened_summary);
        if off.is_some_and(|o| scale.score(&before, &o).abs() >= RELEVANT) {
            relevant.insert(*g);
        }
    }

    // Screen gem changes, then pair the best additions with the cheapest
    // removals.
    let level = build.level.unwrap_or(100);
    let plans = support_plans(&read, &relevant);
    let gem_jobs: Vec<(usize, usize, Vec<String>)> =
        plans.iter().flat_map(|p| p.screens.clone()).collect();
    screened += gem_jobs.iter().map(|j| j.2.len()).sum::<usize>();
    let adds_at: BTreeSet<(usize, usize)> = plans.iter().map(|p| (p.group, p.add_at)).collect();
    let jobs: Vec<(usize, usize, Vec<String>, bool)> = gem_jobs
        .iter()
        .map(|(g, i, ids)| (*g, *i, ids.clone(), adds_at.contains(&(*g, *i))))
        .collect();
    let gem_results = pool.map(
        &original.xml,
        Some(&original.stats),
        jobs,
        |e, (g, i, ids, add)| {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            e.screen_gems(g, i, &ids, if add { DAMAGE_KEYS } else { SCREEN_KEYS })
        },
    )?;
    let mut screens: BTreeMap<(usize, usize, String), Summary> = BTreeMap::new();
    for ((g, i, _), result) in gem_jobs.iter().zip(gem_results) {
        let add = adds_at.contains(&(*g, *i));
        for (id, o) in result {
            let mut s = screened_summary(&o);
            if add {
                s.ehp = before.ehp;
                s.min_hit = before.min_hit;
            }
            screens.insert((*g, *i, id), s);
        }
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    for p in &plans {
        candidates.extend(support_candidates(
            p, &screens, &read, &scale, &before, options,
        ));
    }
    candidates.extend(gem_candidates(&read, &relevant, level, options));

    // Screen gear mods the same way.
    progress("Trying gear mods");
    let gear_jobs: Vec<(String, Vec<ModSwap>)> = read
        .gear
        .iter()
        .filter(|w| !w.mods.is_empty())
        .map(|w| {
            let mut swaps: Vec<ModSwap> = w
                .mods
                .iter()
                .map(|m| ModSwap {
                    remove: m.lines.clone(),
                    add: Vec::new(),
                })
                .collect();
            swaps.extend(w.options.iter().map(|o| ModSwap {
                remove: Vec::new(),
                add: o.lines.clone(),
            }));
            (w.slot.clone(), swaps)
        })
        .collect();
    screened += gear_jobs.iter().map(|j| j.1.len()).sum::<usize>();
    let gear_results = pool.map(
        &original.xml,
        Some(&original.stats),
        gear_jobs.clone(),
        |e, (slot, swaps)| e.screen_gear(&slot, &swaps),
    )?;
    let pairs = gear_pairs(
        &read.gear,
        &gear_jobs,
        &gear_results,
        &scale,
        &before,
        &wanted,
    );
    screened += pairs.iter().map(|p| p.1.len()).sum::<usize>();
    let pair_results = pool.map(
        &original.xml,
        Some(&original.stats),
        pairs.clone(),
        |e, (slot, swaps)| e.screen_gear(&slot, &swaps),
    )?;
    candidates.extend(gear_candidates(
        &read.gear,
        &pairs,
        &pair_results,
        &scale,
        &before,
        &wanted,
        options,
    ));

    // Persistent skills when Spirit is over budget.
    let spirit_groups: Vec<&GemGroup> = if spirit_free < 0.0 && !guide {
        read.groups
            .iter()
            .filter(|g| g.enabled && !g.main && g.gems.iter().any(|x| x.persistent && x.enabled))
            .collect()
    } else {
        Vec::new()
    };
    for g in &spirit_groups {
        let skill = group_skill(g);
        candidates.push(Candidate {
            kind: FixKind::Spirit,
            change: Change::Gems(vec![GemChange::GroupOff { group: g.index }]),
            change_text: format!("Skill group {} ({skill}) switched off", g.index),
            action: format!("Turn off {skill}"),
            place: format!("Skills panel, {skill}"),
            lose: Some(format!("{skill} and what it gives")),
            cost: Cost {
                tag: CostTag::Free,
                item: None,
                divines: None,
            },
            trade_url: None,
            required: true,
            problem: Some("Spirit".into()),
        });
    }

    // Measure every candidate with PoB's full calculation.
    progress("Measuring the best changes");
    let jobs: Vec<Change> = candidates.iter().map(|c| c.change.clone()).collect();
    let measured = measure(pool, &original.xml, &original.stats, jobs)?;
    let confirmed = measured.iter().filter(|m| m.is_some()).count();

    // Spirit: one fix, naming every choice.
    let mut fixes: Vec<Fix> = Vec::new();
    let mut spirit_fix: Option<Fix> = None;
    let mut choices = Vec::new();
    let start_resists = resists(&original.stats);
    let capped = RESISTANCES.map(|e| out(&format!("Missing{e}Resist")) <= 0.0);
    let caps = RESISTANCES
        .map(|e| out(&format!("{e}Resist")) + out(&format!("Missing{e}Resist")).max(0.0));
    let known: BTreeSet<String> = read.warnings.iter().map(|w| warning_key(w)).collect();
    let mut rejected = Vec::new();
    for (c, m) in candidates.iter().zip(&measured) {
        let Some(m) = m else { continue };
        // A change that makes PoB warn (not enough mana, an unmet
        // requirement) is not a fix.
        if let Some(w) = m.warnings.iter().find(|w| !known.contains(&warning_key(w))) {
            rejected.push(format!("{}: {w}", c.action));
            continue;
        }
        // A resistance fix has to raise that resistance.
        if c.kind == FixKind::Resistance {
            let raised = RESISTANCES
                .iter()
                .position(|e| c.problem.as_deref() == Some(format!("{e} Resistance").as_str()))
                .is_some_and(|i| m.resists[i] > start_resists[i]);
            if !raised {
                continue;
            }
        }
        // Nor is one that takes a capped elemental resistance below the cap.
        if let Some(e) = (0..3).find(|i| capped[*i] && m.resists[*i] < start_resists[*i]) {
            rejected.push(format!(
                "{}: {} resistance drops below the cap ({:.0}%)",
                c.action, RESISTANCES[e], m.resists[e]
            ));
            continue;
        }
        let (d, e) = scale.parts(&before, &m.summary);
        let fix = Fix {
            kind: c.kind,
            action: c.action.clone(),
            place: c.place.clone(),
            lose: c.lose.clone(),
            cost: c.cost.clone(),
            damage_pct: d,
            defence_pct: e,
            score: scale.score(&before, &m.summary),
            depends: None,
            score_without: None,
            resolves: resolves(c, m, &original.stats, &caps),
            caution: None,
            problem: c.problem.clone(),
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
        };
        if c.kind == FixKind::Spirit {
            let freed = m.spirit_free.map_or(0.0, |f| f - spirit_free);
            if freed <= 0.0 {
                continue;
            }
            choices.push(SpiritChoice {
                skill: c.action.trim_start_matches("Turn off ").to_owned(),
                spirit: freed,
                damage_pct: d,
                defence_pct: e,
            });
            let enough = m.spirit_free.is_some_and(|f| f >= 0.0);
            let better = match &spirit_fix {
                None => true,
                Some(best) => {
                    let best_enough = best.working.change.contains("enough");
                    (enough && !best_enough) || (enough == best_enough && fix.score > best.score)
                }
            };
            if better {
                let mut f = fix;
                if enough {
                    f.working
                        .change
                        .push_str(", enough to bring Spirit back to zero or above");
                }
                spirit_fix = Some(f);
            }
            continue;
        }
        let mut fix = fix;
        if c.kind == FixKind::Gear && fix.score < EMPTY_SLOTS {
            fix.problem = None;
        }
        if c.required || fix.score >= MIN_SCORE {
            fixes.push(fix);
        }
    }
    if let Some(mut f) = spirit_fix {
        choices.sort_by(|a, b| {
            (b.damage_pct + b.defence_pct).total_cmp(&(a.damage_pct + a.defence_pct))
        });
        f.choices = choices;
        fixes.push(f);
    }

    // Keep the best change per place (two changes to one gem or item
    // cannot both be done) and per thing gained (the same new support or
    // mod is one fix; other places it gives as much are listed on it).
    fixes.sort_by(|a, b| {
        a.problem
            .is_none()
            .cmp(&b.problem.is_none())
            .then(b.score.total_cmp(&a.score))
            .then(a.place.cmp(&b.place))
    });
    let mut places = BTreeSet::new();
    fixes.retain(|f| f.kind == FixKind::Spirit || places.insert(place_key(f)));
    let mut kept: Vec<Fix> = Vec::new();
    for f in fixes {
        match kept
            .iter_mut()
            .find(|k| k.kind == f.kind && k.gain_key() == f.gain_key() && f.kind != FixKind::Spirit)
        {
            Some(k) => {
                if (k.score - f.score).abs() <= 0.05 * k.score.abs().max(1.0) && k.place != f.place
                {
                    k.also.push(f.place.clone());
                }
            }
            None => kept.push(f),
        }
    }
    let mut fixes = kept;

    rank(&mut fixes);
    // One fix per problem: the best.
    let mut solved = BTreeSet::new();
    fixes.retain(|f| f.problem.as_ref().is_none_or(|p| solved.insert(p.clone())));

    // Does each gain need the build's combat conditions? Checked for the
    // fixes the page shows first.
    if !conditions.is_empty() && !fixes.is_empty() {
        progress("Checking combat conditions");
        let shown = fixes.len().min(CONDITION_CHECKED);
        mark_conditions(
            pool,
            xml,
            &conditions,
            &mut fixes[..shown],
            &candidates,
            &scale,
        )?;
    }
    // A fix that needs the conditions ranks by its gain without them.
    rank(&mut fixes);

    // With no gap in defences, empty affix slots are the problem to name.
    if problem == NO_GAP
        && let Some(p) = fixes
            .iter()
            .find_map(|f| f.problem.as_deref().filter(|p| p.contains(" empty ")))
    {
        let (count, rest) = p.split_once(" empty ").unwrap_or(("", p));
        let (slots, item) = rest.split_once(" on your ").unwrap_or((rest, "item"));
        problem = format!("Your {item} has {count} empty {slots}.");
    }

    let mut unfixed = Vec::new();
    for w in &wanted {
        if !fixes
            .iter()
            .any(|f| f.problem.as_deref() == Some(w.name.as_str()))
        {
            unfixed.push(match w.kind {
                FixKind::Attribute => format!(
                    "{} {} short; no gear mod measured covers it without a PoB warning. A passive node or a gem with a lower requirement would.",
                    w.gap.ceil(),
                    w.name
                ),
                _ => format!(
                    "{} {} short of the cap; no gear mod measured adds it without a PoB warning or another resistance dropping.",
                    w.gap.ceil(),
                    w.name.to_lowercase()
                ),
            });
        }
    }
    if spirit_free < 0.0 && !guide && !fixes.iter().any(|f| f.kind == FixKind::Spirit) {
        unfixed.push(format!(
            "{} Spirit over budget; no skill measured frees it.",
            (-spirit_free).ceil()
        ));
    }

    let score_rule = format!(
        "Score = % change in {} + {}% change in the smaller of Total EHP and smallest max hit{}. A fix that needs PoB's combat conditions ranks by its score without them, and goes last when that is under 2.",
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

    let mut found = Fixes {
        build,
        problem,
        guide,
        score_rule,
        damage_label: match scale.damage {
            DamageMeasure::Combined => "DPS",
            DamageMeasure::Hit => "hit DPS",
        },
        defence_double,
        before,
        fixes,
        unfixed,
        rejected,
        screened,
        confirmed,
        tree_searched: false,
        seconds: 0.0,
        assumed,
        condition_vars: conditions.iter().map(|c| c.var.clone()).collect(),
    };
    // The passive tree, last: it is the slow search.
    if options.tree {
        progress("Searching the passive tree");
        let fix = tree_fix(pool, xml, &found)?;
        add_tree(&mut found, fix);
    }
    found.seconds = started.elapsed().as_secs_f64();
    Ok(found)
}

/// Best first: fixes for the build's problems (Spirit over budget, an unmet
/// attribute requirement, an uncapped resistance) first, then the cheapest
/// cost tag, highest score within a tag.
pub(crate) fn rank(fixes: &mut [Fix]) {
    fixes.sort_by(|a, b| {
        a.problem
            .is_none()
            .cmp(&b.problem.is_none())
            // Fixes worth little without the combat conditions go last.
            .then(a.weak_without().cmp(&b.weak_without()))
            .then(a.cost.tag.cmp(&b.cost.tag))
            .then(b.rank_score().total_cmp(&a.rank_score()))
    });
}

/// Adds the passive tree search's result to the fixes.
pub fn add_tree(found: &mut Fixes, fix: Option<Fix>) {
    found.tree_searched = true;
    if let Some(f) = fix.filter(|f| f.score >= MIN_SCORE) {
        found.fixes.retain(|x| x.kind != FixKind::Tree);
        found.fixes.push(f);
        rank(&mut found.fixes);
    }
}

impl Fix {
    /// The score it ranks by: the smaller of its score with and without
    /// the combat conditions.
    fn rank_score(&self) -> f64 {
        self.score_without.map_or(self.score, |w| w.min(self.score))
    }

    /// Worth under MIN_SCORE once the combat conditions are taken out.
    fn weak_without(&self) -> bool {
        self.score_without.is_some_and(|w| w < MIN_SCORE)
    }

    /// What a fix gains: the new support or mod, without its place.
    pub(crate) fn gain_key(&self) -> String {
        let gained = match self
            .action
            .rsplit_once(" also has ")
            .or_else(|| self.action.rsplit_once(" also have "))
            .or_else(|| self.action.rsplit_once(" with "))
        {
            Some((_, gained)) => gained.split(" on ").next().unwrap_or(gained),
            None => &self.action,
        };
        // Tiers of one mod differ only in their numbers.
        gained
            .chars()
            .filter(|c| !c.is_ascii_digit() && !"()-.".contains(*c))
            .collect()
    }
}

/// Where a fix acts, so only the best change per place is kept.
pub(crate) fn place_key(f: &Fix) -> String {
    match f.kind {
        FixKind::Gear | FixKind::Attribute | FixKind::Resistance => format!("gear {}", f.place),
        _ => format!("{} {}", f.place, f.lose.as_deref().unwrap_or(&f.action)),
    }
}

/// The weakest max hit and the next lowest, when the weakest is far below.
pub(crate) fn weak_hit(stats: &pob::StatSheet) -> Option<WeakHit<'static>> {
    let mut hits: Vec<(&str, f64)> = HIT_TYPES
        .iter()
        .filter_map(|t| {
            stats
                .player(&format!("{t}MaximumHitTaken"))
                .map(|v| (*t, v))
        })
        .collect();
    hits.sort_by(|a, b| a.1.total_cmp(&b.1));
    match hits.as_slice() {
        [low, next, ..] if low.1 < WEAK_HIT * next.1 => Some((*low, *next)),
        _ => None,
    }
}

/// The keys PoB reports elemental resistance below the cap with.
pub(crate) const MISSING_RESISTS: [&str; 3] = [
    "MissingFireResist",
    "MissingColdResist",
    "MissingLightningResist",
];

/// The weakest max hit and the next lowest: (damage type, value) each.
type WeakHit<'a> = ((&'a str, f64), (&'a str, f64));

const NO_GAP: &str = "No clear defensive gap: elemental resistances are capped and no damage type hits far harder than the rest.";

fn problem_line(
    spirit_free: f64,
    guide: bool,
    short: &[(&str, &str, f64)],
    uncapped: &[(&str, f64, f64)],
    weak_hit: Option<WeakHit>,
) -> String {
    if spirit_free < 0.0 && !guide {
        return format!(
            "Your skills reserve {} more Spirit than you have, so one of them cannot be on.",
            (-spirit_free).ceil()
        );
    }
    if let Some((_, name, gap)) = short.first() {
        return format!(
            "You are {} {name} short of what your gems and gear need.",
            gap.ceil()
        );
    }
    if !uncapped.is_empty() {
        let list: Vec<String> = uncapped
            .iter()
            .map(|(e, now, missing)| {
                format!("{} at {now:.0}% ({missing:.0} short)", e.to_lowercase())
            })
            .collect();
        return format!("Elemental resistance below the cap: {}.", list.join(", "));
    }
    if let Some(((low, lv), (next, nv))) = weak_hit {
        return format!(
            "{low} hits kill you first: your max {} hit is {}, under 60% of the next lowest ({}, {}).",
            low.to_lowercase(),
            thousands(lv),
            next.to_lowercase(),
            thousands(nv),
        );
    }
    NO_GAP.into()
}

fn thousands(v: f64) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub(crate) fn group_skill(g: &GemGroup) -> String {
    g.skills
        .first()
        .cloned()
        .or_else(|| g.gems.iter().find(|x| !x.support).map(|x| x.name.clone()))
        .unwrap_or_else(|| format!("skill group {}", g.index))
}

/// Support gems a group can take and what to screen for it.
struct SupportPlan {
    group: usize,
    skill: String,
    /// The index an added gem gets.
    add_at: usize,
    /// (group, gem index, ids).
    screens: Vec<(usize, usize, Vec<String>)>,
    /// Higher tiers of a socketed support, by its gem index.
    upgrades: Vec<(usize, String)>,
    adds: Vec<String>,
    /// Socketed supports by gem index.
    socketed: Vec<(usize, String)>,
}

fn support_plans(read: &Read, relevant: &BTreeSet<usize>) -> Vec<SupportPlan> {
    let info = |id: &str| read.supports.get(id);
    // PoE2 allows each support gem once across all skills.
    let in_use: BTreeSet<&str> = read
        .groups
        .iter()
        .filter(|g| g.enabled)
        .flat_map(|g| {
            g.gems
                .iter()
                .filter(|x| x.support && x.enabled)
                .filter_map(|x| x.id.as_deref())
        })
        .collect();
    let mut plans = Vec::new();
    for g in read
        .groups
        .iter()
        .filter(|g| relevant.contains(&g.index) && !g.skills.is_empty())
    {
        let socketed: Vec<(usize, String)> = g
            .gems
            .iter()
            .filter(|x| x.support && x.enabled && !x.from_item)
            .filter_map(|x| x.id.clone().map(|id| (x.index, id)))
            .collect();
        let families: BTreeSet<String> = socketed
            .iter()
            .filter_map(|(_, id)| info(id).and_then(|s| s.family.clone()))
            .collect();
        // The highest tier of each family the group could add.
        let mut best: BTreeMap<String, (u32, String)> = BTreeMap::new();
        for id in &g.supportable {
            if in_use.contains(id.as_str()) {
                continue;
            }
            let Some(s) = info(id) else { continue };
            let family = s.family.clone().unwrap_or_else(|| id.clone());
            let tier = s.tier.unwrap_or(0);
            if families.contains(&family) {
                continue;
            }
            if best.get(&family).is_none_or(|(t, _)| tier > *t) {
                best.insert(family, (tier, id.clone()));
            }
        }
        // New supports are tried on the main skill; other groups that
        // matter get tier upgrades of the supports they have.
        let adds: Vec<String> = if g.main {
            best.into_values().map(|(_, id)| id).collect()
        } else {
            Vec::new()
        };
        let mut upgrades = Vec::new();
        for (index, id) in &socketed {
            let Some(now) = info(id) else { continue };
            let Some(family) = &now.family else { continue };
            let top = g
                .supportable
                .iter()
                .filter(|other| !in_use.contains(other.as_str()))
                .filter_map(|other| info(other).map(|s| (other, s)))
                .filter(|(_, s)| {
                    s.family.as_ref() == Some(family) && s.tier.unwrap_or(0) > now.tier.unwrap_or(0)
                })
                .max_by_key(|(_, s)| s.tier.unwrap_or(0));
            if let Some((other, _)) = top {
                upgrades.push((*index, other.clone()));
            }
        }
        let add_at = g.gems.len() + 1;
        let mut screens: Vec<(usize, usize, Vec<String>)> = adds
            .chunks(SCREEN_CHUNK)
            .map(|c| (g.index, add_at, c.to_vec()))
            .collect();
        for (index, _) in &socketed {
            let mut ids = vec![SCREEN_OFF.to_owned()];
            ids.extend(
                upgrades
                    .iter()
                    .filter(|(i, _)| i == index)
                    .map(|(_, id)| id.clone()),
            );
            screens.push((g.index, *index, ids));
        }
        if screens.is_empty() {
            continue;
        }
        plans.push(SupportPlan {
            group: g.index,
            skill: group_skill(g),
            add_at,
            screens,
            upgrades,
            adds,
            socketed,
        });
    }
    plans
}

fn support_name(read: &Read, id: &str) -> String {
    read.supports
        .get(id)
        .map_or_else(|| id.to_owned(), |s| s.name.clone())
}

fn support_cost(read: &Read, id: &str, options: &FixOptions) -> Cost {
    // A support socketed in a switched-off group is one the player has.
    let owned = read
        .groups
        .iter()
        .filter(|g| !g.enabled)
        .any(|g| g.gems.iter().any(|x| x.id.as_deref() == Some(id)));
    if owned {
        return Cost {
            tag: CostTag::Free,
            item: None,
            divines: None,
        };
    }
    match read
        .supports
        .get(id)
        .and_then(|s| s.tier)
        .filter(|t| *t > 0)
    {
        Some(tier) => Cost {
            tag: CostTag::Currency,
            item: Some(format!("Uncut Support Gem (level {tier})")),
            divines: options
                .prices
                .get(&format!("{UNCUT_SUPPORT}{tier}"))
                .copied(),
        },
        // Lineage supports are not cut from uncut gems.
        None => Cost {
            tag: CostTag::Trade,
            item: Some(support_name(read, id)),
            divines: None,
        },
    }
}

fn support_candidates(
    p: &SupportPlan,
    screens: &BTreeMap<(usize, usize, String), Summary>,
    read: &Read,
    scale: &Scale,
    before: &Summary,
    options: &FixOptions,
) -> Vec<Candidate> {
    let score = |gem: usize, id: &str| {
        screens
            .get(&(p.group, gem, id.to_owned()))
            .map(|s| scale.score(before, s))
    };
    let mut adds: Vec<(f64, &String)> = p
        .adds
        .iter()
        .filter_map(|id| score(p.add_at, id).map(|s| (s, id)))
        .collect();
    adds.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut removals: Vec<(f64, usize, &String)> = p
        .socketed
        .iter()
        .filter_map(|(i, id)| score(*i, SCREEN_OFF).map(|s| (s, *i, id)))
        .collect();
    removals.sort_by(|a, b| b.0.total_cmp(&a.0));

    // (estimate, gem index, old id, new id)
    let mut swaps: Vec<(f64, usize, &String, &String)> = Vec::new();
    for (add, new) in adds.iter().take(CONFIRM_PER_GROUP) {
        for (off, index, old) in removals.iter().take(CONFIRM_PER_GROUP) {
            swaps.push((add + off, *index, old, new));
        }
    }
    for (index, new) in &p.upgrades {
        if let (Some(s), Some((_, old))) = (
            score(*index, new),
            p.socketed.iter().find(|(i, _)| i == index),
        ) {
            swaps.push((s, *index, old, new));
        }
    }
    swaps.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Each socket and each new support once: two swaps sharing either
    // cannot both be done.
    let (mut sockets, mut added) = (BTreeSet::new(), BTreeSet::new());
    swaps
        .into_iter()
        .filter(|s| s.0 >= MIN_SCORE / 2.0)
        .filter(|s| {
            let free = !sockets.contains(&s.1) && !added.contains(s.3);
            if free {
                sockets.insert(s.1);
                added.insert(s.3.clone());
            }
            free
        })
        .take(CONFIRM_PER_GROUP)
        .map(|(_, index, old, new)| {
            let (old_name, new_name) = (support_name(read, old), support_name(read, new));
            Candidate {
                kind: FixKind::Support,
                change: Change::Gems(vec![GemChange::Gem {
                    group: p.group,
                    gem: index,
                    id: new.clone(),
                }]),
                change_text: format!(
                    "Skill group {}, gem {index}: {old_name} replaced by {new_name}",
                    p.group
                ),
                action: format!("Replace {old_name} with {new_name} on {}", p.skill),
                place: format!("Skills panel, {}", p.skill),
                lose: Some(old_name),
                cost: support_cost(read, new, options),
                trade_url: None,
                required: false,
                problem: None,
            }
        })
        .collect()
}

/// Skill gems below the level the character can use, or below 20% quality.
fn gem_candidates(
    read: &Read,
    relevant: &BTreeSet<usize>,
    level: u32,
    options: &FixOptions,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    for g in read.groups.iter().filter(|g| relevant.contains(&g.index)) {
        for gem in g
            .gems
            .iter()
            .filter(|x| !x.support && x.enabled && !x.from_item)
        {
            let Some(now) = gem.level else { continue };
            // The highest level the character's level and attributes allow.
            let target = gem.met_level.or_else(|| {
                let cap = gem.max_level.unwrap_or(gem.level_reqs.len() as u32);
                gem.level_reqs
                    .iter()
                    .enumerate()
                    .filter(|(i, req)| (*i as u32) < cap && **req <= level)
                    .map(|(i, _)| i as u32 + 1)
                    .max()
            });
            let place = format!("Skills panel, {}", gem.name);
            if let Some(target) = target.filter(|t| *t > now) {
                let base = if gem.persistent {
                    UNCUT_SPIRIT
                } else {
                    UNCUT_SKILL
                };
                let kind = if gem.persistent { "Spirit" } else { "Skill" };
                out.push(Candidate {
                    kind: FixKind::GemLevel,
                    change: Change::Gems(vec![GemChange::Level {
                        group: g.index,
                        gem: gem.index,
                        value: target,
                    }]),
                    change_text: format!("{} level {now} -> {target}", gem.name),
                    action: format!("Raise {} from level {now} to {target}", gem.name),
                    place: place.clone(),
                    lose: None,
                    cost: Cost {
                        tag: CostTag::Currency,
                        item: Some(format!("Uncut {kind} Gem (level {target})")),
                        divines: options.prices.get(&format!("{base}{target}")).copied(),
                    },
                    trade_url: None,
                    required: false,
                    problem: None,
                });
            }
            if gem.quality < 20.0 {
                out.push(Candidate {
                    kind: FixKind::GemQuality,
                    change: Change::Gems(vec![GemChange::Quality {
                        group: g.index,
                        gem: gem.index,
                        value: 20,
                    }]),
                    change_text: format!("{} quality {}% -> 20%", gem.name, gem.quality),
                    action: format!("Raise {}'s quality from {}% to 20%", gem.name, gem.quality),
                    place,
                    lose: None,
                    cost: Cost {
                        tag: CostTag::Currency,
                        item: Some("Gemcutter's Prism".into()),
                        divines: options.prices.get(PRISM).copied(),
                    },
                    trade_url: None,
                    required: false,
                    problem: None,
                });
            }
        }
    }
    out
}

/// A stat the build is short of: an attribute below a requirement, or an
/// elemental resistance below the cap. Gear mods that add it are measured
/// even when the score would not pick them.
#[derive(Debug, Clone)]
struct Wanted {
    /// "Strength", "Fire Resistance".
    name: String,
    /// The mod that gives it with others: "all Attributes".
    with: &'static str,
    kind: FixKind,
    /// How much is missing.
    gap: f64,
}

impl Wanted {
    fn in_lines(&self, lines: &[String]) -> bool {
        lines
            .iter()
            .any(|l| l.contains(&self.name) || l.contains(self.with))
    }
}

/// Per slot: the best screened additions, each paired with the cheapest
/// mod of the same kind to give up.
fn gear_pairs(
    gear: &[WornMods],
    jobs: &[(String, Vec<ModSwap>)],
    results: &[Vec<pob::ScreenedSwap>],
    scale: &Scale,
    before: &Summary,
    wanted: &[Wanted],
) -> Vec<(String, Vec<ModSwap>)> {
    let mut out = Vec::new();
    for ((slot, _), screened) in jobs.iter().zip(results) {
        let Some(w) = gear.iter().find(|w| &w.slot == slot) else {
            continue;
        };
        let n = w.mods.len();
        let score = |i: usize| scale.score(before, &screened[i].summary);
        let mut adds: Vec<(f64, usize)> = (0..w.options.len()).map(|i| (score(n + i), i)).collect();
        adds.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut chosen: Vec<usize> = adds.iter().take(3).map(|a| a.1).collect();
        for want in wanted {
            if let Some((_, i)) = adds
                .iter()
                .find(|(_, i)| want.in_lines(&w.options[*i].lines))
            {
                chosen.push(*i);
            }
        }
        let mut swaps = Vec::new();
        for i in chosen {
            let o = &w.options[i];
            // The two cheapest mods of the same kind to give up: the
            // cheapest by the screen can still uncap a resistance.
            let mut same: Vec<usize> = (0..n)
                .filter(|m| w.mods[*m].kind.as_deref() == Some(o.kind.as_str()))
                .collect();
            // A free prefix or suffix slot takes the mod without giving one up.
            let full = same.len() >= AFFIXES;
            // PoB gives movement speed no value; no player gives it up.
            same.retain(|m| !w.mods[*m].text.iter().any(|t| t.contains("Movement Speed")));
            same.sort_by(|a, b| score(*b).total_cmp(&score(*a)));
            if !full {
                let swap = ModSwap {
                    remove: Vec::new(),
                    add: o.lines.clone(),
                };
                if !swaps.contains(&swap) {
                    swaps.push(swap);
                }
                continue;
            }
            for m in same.into_iter().take(2) {
                let swap = ModSwap {
                    remove: w.mods[m].lines.clone(),
                    add: o.lines.clone(),
                };
                if !swaps.contains(&swap) {
                    swaps.push(swap);
                }
            }
        }
        // All free slots of one kind filled at once with the best mods
        // that do not share a stat: the item a player would look for.
        for kind in ["Prefix", "Suffix"] {
            let free = AFFIXES.saturating_sub(
                w.mods
                    .iter()
                    .filter(|m| m.kind.as_deref() == Some(kind))
                    .count(),
            );
            let mut stems: Vec<String> = Vec::new();
            let mut lines: Vec<String> = Vec::new();
            let mut taken = 0;
            for (s, i) in &adds {
                let o = &w.options[*i];
                if taken == free || *s < MIN_SCORE / 2.0 {
                    break;
                }
                let own: Vec<String> = o.lines.iter().map(|l| stem(l)).collect();
                if o.kind != kind || own.iter().any(|x| stems.contains(x)) {
                    continue;
                }
                stems.extend(own);
                lines.extend(o.lines.iter().cloned());
                taken += 1;
            }
            if taken >= 2 {
                swaps.push(ModSwap {
                    remove: Vec::new(),
                    add: lines,
                });
            }
        }
        if !swaps.is_empty() {
            out.push((slot.clone(), swaps));
        }
    }
    out
}

/// A mod line without its numbers ("+# to maximum Life").
fn stem(line: &str) -> String {
    let mut out = String::new();
    for c in line.chars() {
        if c.is_ascii_digit() || c == '.' {
            if !out.ends_with('#') {
                out.push('#');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The base's mods that make up `lines`, in order; None if any line is
/// not one of them.
fn options_for<'a>(w: &'a WornMods, lines: &[String]) -> Option<Vec<&'a ModOption>> {
    let mut out = Vec::new();
    let mut rest = lines;
    while !rest.is_empty() {
        let o = w
            .options
            .iter()
            .find(|o| !o.lines.is_empty() && rest.starts_with(&o.lines))?;
        out.push(o);
        rest = &rest[o.lines.len()..];
    }
    Some(out)
}

/// "an amulet", "a helmet", "boots", "gloves".
pub(crate) fn with_article(what: &str) -> String {
    if what.ends_with('s') {
        what.to_owned()
    } else if what.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("an {what}")
    } else {
        format!("a {what}")
    }
}

pub(crate) fn slot_name(slot: &str) -> String {
    match slot {
        "Body Armour" => "body armour".into(),
        "Weapon 1" => "weapon".into(),
        "Weapon 2" => "off-hand".into(),
        "Ring 1" => "left ring".into(),
        "Ring 2" => "right ring".into(),
        other => other.to_lowercase(),
    }
}

fn gear_candidates(
    gear: &[WornMods],
    pairs: &[(String, Vec<ModSwap>)],
    results: &[Vec<pob::ScreenedSwap>],
    scale: &Scale,
    before: &Summary,
    wanted: &[Wanted],
    options: &FixOptions,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    for ((slot, swaps), screened) in pairs.iter().zip(results) {
        let Some(w) = gear.iter().find(|w| &w.slot == slot) else {
            continue;
        };
        let mut ranked: Vec<(f64, usize)> = screened
            .iter()
            .enumerate()
            .map(|(i, s)| (scale.score(before, &s.summary), i))
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        // A second swap is measured only when the best gives up a
        // resistance (it may uncap it).
        let gives_resist = |i: usize| {
            w.mods.iter().any(|m| {
                m.lines == swaps[i].remove && m.text.iter().any(|t| t.contains("Resistance"))
            })
        };
        let mut keep: Vec<(usize, Option<&Wanted>)> = Vec::new();
        for (_, i) in ranked.iter().filter(|(s, _)| *s >= MIN_SCORE / 2.0) {
            let more = keep.len() < CONFIRM_PER_SLOT && keep.iter().all(|(k, _)| gives_resist(*k));
            if !more {
                break;
            }
            keep.push((*i, None));
        }
        // The best addition in free slots gives nothing up: always weigh it.
        if let Some((_, i)) = ranked
            .iter()
            .find(|(s, i)| *s >= MIN_SCORE / 2.0 && swaps[*i].remove.is_empty())
            && !keep.iter().any(|(k, _)| k == i)
        {
            keep.push((*i, None));
        }
        for want in wanted {
            if let Some((_, i)) = ranked.iter().find(|(_, i)| want.in_lines(&swaps[*i].add)) {
                match keep.iter_mut().find(|(k, _)| k == i) {
                    Some(k) => k.1 = Some(want),
                    None => keep.push((*i, Some(want))),
                }
            }
        }
        for (i, want) in keep {
            let swap = &swaps[i];
            let removed = w.mods.iter().find(|m| m.lines == swap.remove);
            if removed.is_none() && !swap.remove.is_empty() {
                continue;
            }
            let Some(added_mods) = options_for(w, &swap.add) else {
                continue;
            };
            let what = slot_name(slot);
            let ranges: Vec<String> = added_mods
                .iter()
                .flat_map(|o| o.ranges.iter().cloned())
                .collect();
            let added = match ranges.as_slice() {
                [one] => one.clone(),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                [] => continue,
            };
            let kind = added_mods[0].kind.to_lowercase();
            let free = if added_mods.len() > 1 {
                format!("{} free {kind} slots", added_mods.len())
            } else {
                format!("a free {kind} slot")
            };
            let trade: Vec<TradeStat> = added_mods
                .iter()
                .flat_map(|o| o.trade.iter().cloned())
                .collect();
            let removed_text = removed.map(|m| m.text.join(" / "));
            out.push(Candidate {
                kind: want.map_or(FixKind::Gear, |w| w.kind),
                change: Change::Item {
                    slot: slot.clone(),
                    raw: screened[i].raw.clone(),
                },
                change_text: match &removed_text {
                    Some(r) => format!(
                        "{slot} ({}): \"{r}\" replaced by \"{}\" (middle of its roll range)",
                        w.base,
                        swap.add.join(" / ")
                    ),
                    None => format!(
                        "{slot} ({}): \"{}\" added in {free} (middle of its roll range)",
                        w.base,
                        swap.add.join(" / "),
                    ),
                },
                action: match &removed_text {
                    Some(r) => format!(
                        "Replace \"{r}\" on your {what} with {added}{}",
                        want.map_or(String::new(), |w| format!(" (for your {})", w.name)),
                    ),
                    None => format!(
                        "Get {} that also {} {added}{}",
                        with_article(&what),
                        if what.ends_with('s') { "have" } else { "has" },
                        want.map_or(String::new(), |w| format!(" (for your {})", w.name)),
                    ),
                },
                place: format!("{slot} slot"),
                lose: removed_text.clone(),
                cost: Cost {
                    tag: CostTag::Trade,
                    item: Some(w.base.clone()),
                    divines: None,
                },
                trade_url: options
                    .league
                    .as_deref()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| trade_link(l, &w.base, &trade)),
                required: want.is_some(),
                problem: want.map(|w| w.name.clone()).or_else(|| {
                    (swap.remove.is_empty() && added_mods.len() > 1)
                        .then(|| format!("{} empty {kind} slots on your {what}", added_mods.len()))
                }),
            });
        }
    }
    out
}

/// A trade search for the same base with the new mod at its tier's lowest roll.
pub(crate) fn trade_link(league: &str, base: &str, stats: &[TradeStat]) -> String {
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
        },
        "sort": { "price": "asc" },
    });
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        crate::gear::encode(league.trim()),
        crate::gear::encode(&query.to_string())
    )
}

/// Each change measured by PoB's full calculation on a copy of the build;
/// a change PoB cannot settle is left out.
fn measure(
    pool: &Pool,
    xml: &str,
    stats: &pob::StatSheet,
    jobs: Vec<Change>,
) -> Result<Vec<Option<Measured>>> {
    Ok(pool.map(xml, Some(stats), jobs, measure_one)?)
}

pub(crate) fn measure_one(e: &pob::Engine, change: Change) -> pob::Result<Option<Measured>> {
    Ok(match change {
        Change::Gems(changes) => {
            e.with_gems(&changes, &["SpiritUnreserved"])
                .ok()
                .map(|(calc, values, warnings)| Measured {
                    summary: Summary::from_stats(&calc.stats),
                    spirit_free: values.get("SpiritUnreserved").copied(),
                    resists: resists(&calc.stats),
                    attributes: attributes(&calc.stats),
                    warnings,
                })
        }
        Change::Tree { remove, add } => e.try_tree(&remove, &add).ok().and_then(|t| {
            (t.points_after == t.points_before && t.asc_after == t.asc_before).then(|| Measured {
                summary: Summary::from_stats(&t.calc.stats),
                spirit_free: None,
                resists: resists(&t.calc.stats),
                attributes: attributes(&t.calc.stats),
                warnings: t.new_warnings,
            })
        }),
        Change::Item { slot, raw } => {
            e.with_item(&raw, &slot)
                .ok()
                .map(|(calc, warnings)| Measured {
                    summary: Summary::from_stats(&calc.stats),
                    spirit_free: None,
                    resists: resists(&calc.stats),
                    attributes: attributes(&calc.stats),
                    warnings,
                })
        }
    })
}

/// Remeasures each fix without the build's combat conditions and flags the
/// ones whose gain depends on them.
pub(crate) fn mark_conditions(
    pool: &Pool,
    xml: &str,
    conditions: &[&pob::Assumption],
    fixes: &mut [Fix],
    candidates: &[Candidate],
    scale: &Scale,
) -> Result<()> {
    let vars: Vec<&str> = conditions.iter().map(|c| c.var.as_str()).collect();
    let realistic = pob::config_xml::without_inputs(xml, &vars)?;
    let mut index = Vec::new();
    // The first job is the build without its conditions and no change.
    let mut jobs = vec![Change::Gems(Vec::new())];
    for (i, f) in fixes.iter().enumerate() {
        let change = f.working.change.split(", enough").next().unwrap_or("");
        if let Some(c) = candidates.iter().find(|c| c.change_text == change) {
            index.push(i);
            jobs.push(c.change.clone());
        }
    }
    let measured = pool.map(&realistic, None, jobs, measure_one)?;
    let Some(Some(base)) = measured.first() else {
        return Ok(());
    };
    let base = base.summary;
    let labels: Vec<&str> = conditions.iter().map(|c| c.label.as_str()).collect();
    for (i, m) in index.into_iter().zip(measured.into_iter().skip(1)) {
        let f = &mut fixes[i];
        let Some(m) = m else { continue };
        let (d, e) = scale.parts(&base, &m.summary);
        let score = d + scale.defence_weight * e;
        if (score - f.score).abs() > (CONDITION_SHARE * f.score.abs()).max(MIN_SCORE) {
            f.score_without = Some(score);
            f.depends = Some(format!(
                "Depends on the combat conditions set in PoB ({}). Without them: {:+.1}% damage, {:+.1}% defence.",
                if conditions.len() <= 3 {
                    labels.join(", ")
                } else {
                    format!("{} of them", conditions.len())
                },
                d,
                e,
            ));
        }
    }
    Ok(())
}

/// The best one-step passive tree swap, same point count, from the tree
/// plan (it measures each step by reloading the changed build). About a
/// minute: the page runs it after the other fixes.
pub fn tree_fix(pool: &Pool, xml: &str, found: &Fixes) -> Result<Option<Fix>> {
    let scale = Scale {
        damage: if found.damage_label == "DPS" {
            DamageMeasure::Combined
        } else {
            DamageMeasure::Hit
        },
        defence_weight: if found.defence_double { 2.0 } else { 1.0 },
    };
    let before = &found.before;
    let options = crate::PlanOptions {
        kept: found.condition_vars.clone(),
        goal: if found.defence_double {
            crate::Goal::Survival
        } else {
            crate::Goal::Damage
        },
        steps: 1,
        ..Default::default()
    };
    let plan = match crate::plan(pool, xml, &options, &|_| {}, &|| false) {
        Ok(p) => p,
        Err(crate::Error::Analysis(_)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(step) = plan.steps.first() else {
        return Ok(None);
    };
    let names = |nodes: &[pob::NodeRef]| {
        nodes
            .iter()
            .map(|n| n.name.clone())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (d, e) = scale.parts(before, &step.after);
    let keystones: Vec<&str> = step
        .drop
        .iter()
        .filter(|n| n.kind == "Keystone")
        .map(|n| n.name.as_str())
        .collect();
    let caution = (!keystones.is_empty()).then(|| {
        format!(
            "Drops {}: PoB measures the numbers, not whether the build still plays without it (mana sustain, for one).",
            keystones.join(" and ")
        )
    });
    let pob_version = &found.build.pob_version;
    let assumed = &found.assumed;
    Ok(Some(Fix {
        kind: FixKind::Tree,
        action: format!("Respec {} into {}", names(&step.drop), names(&step.take)),
        place: "Passive tree".into(),
        lose: Some(names(&step.drop)),
        cost: Cost {
            tag: CostTag::Gold,
            item: None,
            divines: None,
        },
        damage_pct: d,
        defence_pct: e,
        score: scale.score(before, &step.after),
        depends: None,
        score_without: None,
        resolves: None,
        caution,
        problem: None,
        trade_url: None,
        also: Vec::new(),
        choices: Vec::new(),
        working: Working {
            change: format!(
                "Passive tree: took {}, refunded {}",
                names(&step.take),
                names(&step.drop)
            ),
            before: *before,
            after: step.after,
            pob_version: pob_version.to_owned(),
            assumed: assumed.to_vec(),
        },
    }))
}
