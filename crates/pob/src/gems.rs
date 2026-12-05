//! Gem what-ifs: swap a support, change a skill gem's level or quality, or
//! turn a gem or a whole skill group off, with PoB recalculating fully. The
//! build is restored afterwards and checked byte-identical before anything
//! else is read.

use std::collections::BTreeMap;

use mlua::Table;
use serde::{Deserialize, Serialize};

use crate::engine::read_outputs;
use crate::{Calculation, Engine, Error, Outputs, Result, StatSheet};

/// The screen id for "the gem switched off".
pub const SCREEN_OFF: &str = "off";

/// One skill group as PoB holds it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GemGroup {
    /// PoB's 1-based group index.
    pub index: usize,
    pub label: String,
    /// The item slot it is socketed in, when PoB records one.
    pub slot: String,
    pub enabled: bool,
    /// Counted in Full DPS.
    pub full_dps: bool,
    /// The build's main skill group.
    pub main: bool,
    /// Granted by an item or the tree rather than socketed.
    pub source: bool,
    pub gems: Vec<Gem>,
    /// The active skills PoB makes from the group.
    pub skills: Vec<String>,
    /// Support gem ids PoB says can support one of those skills.
    pub supportable: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gem {
    /// PoB's 1-based index in the group.
    pub index: usize,
    pub name: String,
    pub id: Option<String>,
    pub support: bool,
    pub level: Option<u32>,
    pub quality: f64,
    pub enabled: bool,
    /// The highest level the gem reaches by itself (PoB's data).
    pub max_level: Option<u32>,
    /// How many levels PoB has data for.
    pub levels: Option<u32>,
    /// PoB's tier: for supports, the uncut support gem level that makes it.
    pub tier: Option<u32>,
    pub family: Option<String>,
    pub gem_type: Option<String>,
    /// Character level the gem's current level needs.
    pub req_level: Option<u32>,
    /// The character level each gem level needs (index 0 is level 1).
    #[serde(default)]
    pub level_reqs: Vec<u32>,
    /// The highest level the character can use now: level and attribute
    /// requirements met (skill gems only).
    #[serde(default)]
    pub met_level: Option<u32>,
    /// A persistent skill: it reserves Spirit while it is on.
    #[serde(default)]
    pub persistent: bool,
    pub from_item: bool,
}

/// A support gem's PoB data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportInfo {
    pub name: String,
    pub tier: Option<u32>,
    pub family: Option<String>,
    pub req_str: Option<f64>,
    pub req_dex: Option<f64>,
    pub req_int: Option<f64>,
    /// Character level the support needs.
    #[serde(default)]
    pub req_level: u32,
}

/// A change to the build's gems. Group and gem are PoB's 1-based indices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum GemChange {
    /// Replace a gem with another (by PoB gem id).
    Gem {
        group: usize,
        gem: usize,
        id: String,
    },
    /// Add a gem to a group.
    Add { group: usize, id: String },
    Level {
        group: usize,
        gem: usize,
        value: u32,
    },
    Quality {
        group: usize,
        gem: usize,
        value: u32,
    },
    /// Untick one gem.
    GemOff { group: usize, gem: usize },
    /// Untick a whole skill group.
    GroupOff { group: usize },
}

impl Engine {
    /// Every skill group in the loaded build.
    pub fn gem_groups(&self) -> Result<Vec<GemGroup>> {
        let json: String = self.call("bd_gem_groups", ())?;
        serde_json::from_str(&json).map_err(|e| Error::Pob(format!("gem groups: {e}")))
    }

    /// PoB's data on support gems, by id.
    pub fn support_info(&self, ids: &[&str]) -> Result<BTreeMap<String, SupportInfo>> {
        let json: String = self.call("bd_support_info", ids.to_vec())?;
        // An empty Lua table encodes as an array.
        if json == "[]" {
            return Ok(BTreeMap::new());
        }
        serde_json::from_str(&json).map_err(|e| Error::Pob(format!("support info: {e}")))
    }

    /// The build with gem changes: PoB's settled result, the requested
    /// outputs and PoB's warnings.
    pub fn with_gems(
        &self,
        changes: &[GemChange],
        keys: &[&str],
    ) -> Result<(Calculation, Outputs, Vec<String>)> {
        let changes = self.changes_table(changes)?;
        let (saved, passes, values, warnings): (
            Option<String>,
            u32,
            Option<Table>,
            Option<Vec<String>>,
        ) = self.call("bd_with_gems", (changes, keys.to_vec()))?;
        let (Some(xml), Some(values)) = (saved, values) else {
            return Err(Error::Unsettled {
                passes,
                changing: Vec::new(),
            });
        };
        let stats = StatSheet::from_build_xml(&xml)?;
        Ok((
            Calculation { xml, stats, passes },
            read_outputs(values)?,
            warnings.unwrap_or_default(),
        ))
    }

    /// One recalculation with gem changes, returning only the requested
    /// outputs: a quick screen. Confirm what it finds with
    /// [`Engine::with_gems`].
    pub fn probe_gems(&self, changes: &[GemChange], keys: &[&str]) -> Result<Outputs> {
        let changes = self.changes_table(changes)?;
        let values: Table = self.call("bd_probe_gems", (changes, keys.to_vec()))?;
        read_outputs(values)
    }

    /// Screens gems for one place in a skill group with PoB's fast
    /// calculator (the one its gem picker sorts by): each id is tried as gem
    /// `gem` of `group` (or as an added gem when `gem` is past the end);
    /// [`SCREEN_OFF`] tries the group without that gem.
    /// Minion values are asked for as "Minion.<key>". EHP is only worked out
    /// when an EHP or max hit key is asked for. A screen only ranks;
    /// confirm with [`Engine::with_gems`].
    pub fn screen_gems(
        &self,
        group: usize,
        gem: usize,
        ids: &[&str],
        keys: &[&str],
    ) -> Result<BTreeMap<String, Outputs>> {
        let table: Table =
            self.call("bd_screen_gems", (group, gem, ids.to_vec(), keys.to_vec()))?;
        table
            .pairs::<String, Table>()
            .map(|pair| {
                let (id, values) = pair?;
                Ok((id, read_outputs(values)?))
            })
            .collect()
    }

    fn changes_table(&self, changes: &[GemChange]) -> Result<Table> {
        let list = self.lua.create_table()?;
        for (i, change) in changes.iter().enumerate() {
            let t = self.lua.create_table()?;
            let (op, group) = match change {
                GemChange::Gem { group, gem, id } => {
                    t.set("gem", *gem)?;
                    t.set("id", id.as_str())?;
                    ("gem", group)
                }
                GemChange::Add { group, id } => {
                    t.set("id", id.as_str())?;
                    ("add", group)
                }
                GemChange::Level { group, gem, value } => {
                    t.set("gem", *gem)?;
                    t.set("value", *value)?;
                    ("level", group)
                }
                GemChange::Quality { group, gem, value } => {
                    t.set("gem", *gem)?;
                    t.set("value", *value)?;
                    ("quality", group)
                }
                GemChange::GemOff { group, gem } => {
                    t.set("gem", *gem)?;
                    ("gemOff", group)
                }
                GemChange::GroupOff { group } => ("groupOff", group),
            };
            t.set("op", op)?;
            t.set("group", *group)?;
            list.set(i + 1, t)?;
        }
        Ok(list)
    }
}

/// These need a PoB2 install: set `MIRRORBOUND_POB_DIR` and run with
/// `--include-ignored`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Install;

    fn engine() -> Engine {
        let dir = std::env::var("MIRRORBOUND_POB_DIR")
            .expect("MIRRORBOUND_POB_DIR must point at a PoB2 install");
        Engine::start(&Install::open(dir).unwrap()).unwrap()
    }

    fn fixture(name: &str) -> String {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/builds");
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    /// Each kind of gem change must change PoB's numbers, survive being
    /// written to a build file (a fresh PoB loading that file gets exactly
    /// the same stats), and leave the loaded build exactly as it was.
    #[test]
    #[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
    fn gem_changes_round_trip_exactly() {
        let xml = fixture("1B7QzZH4WI31.xml");
        let e = engine();
        let original = e.load(&xml).unwrap();
        let groups = e.gem_groups().unwrap();
        let main = groups.iter().find(|g| g.main).expect("main group");
        assert!(!main.supportable.is_empty());
        let skill = main.gems.iter().find(|g| !g.support).expect("skill gem");
        let support = main.gems.iter().find(|g| g.support).expect("a support");
        let used: Vec<&str> = main.gems.iter().filter_map(|g| g.id.as_deref()).collect();
        let other = main
            .supportable
            .iter()
            .find(|id| !used.contains(&id.as_str()))
            .expect("an unused support");
        let level = skill.level.unwrap();
        let changes = [
            GemChange::Gem {
                group: main.index,
                gem: support.index,
                id: other.clone(),
            },
            GemChange::Level {
                group: main.index,
                gem: skill.index,
                value: level - 5,
            },
            GemChange::Quality {
                group: main.index,
                gem: skill.index,
                value: if skill.quality > 0.0 { 0 } else { 20 },
            },
            GemChange::Add {
                group: main.index,
                id: other.clone(),
            },
            GemChange::GemOff {
                group: main.index,
                gem: support.index,
            },
            GemChange::GroupOff { group: main.index },
        ];
        for change in changes {
            let (calc, _, _) = e.with_gems(std::slice::from_ref(&change), &[]).unwrap();
            // A gem's quality may give nothing PoB counts (Ice Shot's does
            // not), so for it only the written build has to differ.
            if matches!(change, GemChange::Quality { .. }) {
                assert_ne!(calc.xml, original.xml, "{change:?} not written");
            } else {
                assert!(
                    !original.stats.diff(&calc.stats).is_empty(),
                    "{change:?} changed nothing"
                );
            }
            let fresh = engine().load(&calc.xml).unwrap();
            assert_eq!(calc.stats.diff(&fresh.stats), [], "{change:?} round trip");
            assert_eq!(
                e.ensure_original().unwrap(),
                original.xml,
                "{change:?} restored"
            );
        }
        // Screening probes agree with the settled result for a swap.
        let swap = [GemChange::Gem {
            group: main.index,
            gem: support.index,
            id: other.clone(),
        }];
        let (calc, settled, _) = e.with_gems(&swap, &["CombinedDPS", "TotalEHP"]).unwrap();
        let probed = e.probe_gems(&swap, &["CombinedDPS", "TotalEHP"]).unwrap();
        assert_eq!(settled, probed);
        assert!(calc.passes <= 2);
        // The swap is written as the new gem.
        let (calc, _, _) = e
            .with_gems(
                &[GemChange::Gem {
                    group: main.index,
                    gem: support.index,
                    id: other.clone(),
                }],
                &[],
            )
            .unwrap();
        let name = &e.support_info(&[other.as_str()]).unwrap()[other].name;
        assert!(calc.xml.contains(&format!("nameSpec=\"{name}\"")), "{name}");
    }

    /// The fast screen must rank as PoB's full calculation does (its best
    /// swap's damage confirmed by a settled run) and leave the build intact.
    #[test]
    #[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
    fn screen_agrees_with_settled_result() {
        let e = engine();
        let original = e.load(&fixture("1B7QzZH4WI31.xml")).unwrap();
        let groups = e.gem_groups().unwrap();
        let main = groups.iter().find(|g| g.main).unwrap();
        let support = main.gems.iter().find(|g| g.support).unwrap();
        let mut ids: Vec<&str> = main.supportable.iter().map(String::as_str).collect();
        ids.push(SCREEN_OFF);
        let keys = ["FullDPS", "TotalEHP"];
        let screened = e
            .screen_gems(main.index, support.index, &ids, &keys)
            .unwrap();
        assert_eq!(e.ensure_original().unwrap(), original.xml);
        let off = screened[SCREEN_OFF]["FullDPS"];
        let (best, value) = screened
            .iter()
            .filter(|(id, _)| id.as_str() != SCREEN_OFF)
            .map(|(id, v)| (id.clone(), v["FullDPS"]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let (_, settled, _) = e
            .with_gems(
                &[GemChange::Gem {
                    group: main.index,
                    gem: support.index,
                    id: best,
                }],
                &keys,
            )
            .unwrap();
        assert_eq!(settled["FullDPS"], value);
        let (_, without, _) = e
            .with_gems(
                &[GemChange::GemOff {
                    group: main.index,
                    gem: support.index,
                }],
                &keys,
            )
            .unwrap();
        assert_eq!(without["FullDPS"], off);
    }

    #[test]
    #[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
    fn bad_change_is_refused_and_build_kept() {
        let e = engine();
        let original = e.load(&fixture("1B7QzZH4WI31.xml")).unwrap();
        assert!(
            e.with_gems(&[GemChange::GroupOff { group: 999 }], &[])
                .is_err()
        );
        let groups = e.gem_groups().unwrap();
        let g = groups.iter().find(|g| g.main).unwrap().index;
        let bad = GemChange::Gem {
            group: g,
            gem: 1,
            id: "Metadata/Nope".into(),
        };
        assert!(e.with_gems(&[bad], &[]).is_err());
        assert_eq!(e.ensure_original().unwrap(), original.xml);
    }
}
