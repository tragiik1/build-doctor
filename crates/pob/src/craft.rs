//! Real mod swaps on worn items: what each worn rare has (matched to PoB's
//! mod table), what its base can still roll, and screens of "this mod
//! instead of that one" with PoB's fast calculator. A screened swap is
//! confirmed with [`Engine::with_item`] on the swapped item's text.

use mlua::Table;
use serde::{Deserialize, Serialize};

use crate::{Engine, Error, Result, Summary};

/// A worn rare or magic item and its mods.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WornMods {
    /// PoB's slot name.
    pub slot: String,
    pub name: String,
    pub base: String,
    pub rarity: String,
    pub item_level: Option<u32>,
    /// The trade site's category for the slot ("armour.chest").
    pub trade_category: Option<String>,
    pub mods: Vec<WornMod>,
    /// Mod groups the base can roll at its item level that the item does
    /// not have, each at its best tier there.
    pub options: Vec<ModOption>,
}

/// One explicit mod on a worn item.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WornMod {
    /// PoB's 1-based explicit line indices (a hybrid mod has two).
    pub lines: Vec<usize>,
    pub text: Vec<String>,
    /// PoB's mod id, when the line matches its mod table.
    pub id: Option<String>,
    /// "Prefix" or "Suffix", when matched.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub group: Option<String>,
    /// Item level the matched tier needs.
    pub tier_level: Option<u32>,
}

/// A mod a base can roll.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModOption {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub group: String,
    /// Item level the tier needs.
    pub level: u32,
    /// The mod's lines at the middle of the tier's roll range.
    pub lines: Vec<String>,
    /// The tier's lines with their roll ranges.
    pub ranges: Vec<String>,
    /// The trade site's stats for the lines it lists, with the tier's lowest roll.
    #[serde(default)]
    pub trade: Vec<TradeStat>,
    /// Character level an item with this tier needs (PoB: 80% of the
    /// tier's level, rounded down).
    #[serde(default)]
    pub need: u32,
    /// The item already has a mod of this group (listed only with
    /// [`Engine::gear_mods_at`], for a better tier).
    #[serde(default)]
    pub have: bool,
    /// With [`Engine::gear_mods_at`]: the group's top tier, when the
    /// character cannot wear it yet.
    #[serde(default)]
    pub later: Option<Box<ModOption>>,
    /// With [`Engine::gear_mods_at`]: no tier of the group fits the
    /// character's level; this is the top tier.
    #[serde(default)]
    pub only_later: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeStat {
    pub id: String,
    pub min: Option<f64>,
}

/// A worn item as [`Engine::build_parts`] reads it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WornItem {
    pub slot: String,
    pub name: String,
    pub base: String,
    pub rarity: String,
    /// Character level the item needs.
    pub req_level: u32,
    pub trade_category: Option<String>,
    /// The item's text as PoB writes it.
    pub raw: String,
}

/// What a build is made of, for comparing builds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildParts {
    pub items: Vec<WornItem>,
    /// Allocated main-tree nodes (not class start, sockets or attribute
    /// choices).
    pub nodes: Vec<crate::NodeRef>,
    /// Allocated ascendancy nodes.
    pub ascendancy: Vec<crate::NodeRef>,
}

/// A swap to screen: explicit lines taken out, lines put in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModSwap {
    pub remove: Vec<usize>,
    pub add: Vec<String>,
}

/// A screened swap: PoB's quick numbers and the swapped item's text.
#[derive(Debug, Clone)]
pub struct ScreenedSwap {
    pub summary: Summary,
    pub raw: String,
}

impl Engine {
    /// Every worn rare or magic item a trade search can replace, with its
    /// mods and what its base can still roll.
    pub fn gear_mods(&self) -> Result<Vec<WornMods>> {
        let json: String = self.call("bd_gear_mods", ())?;
        if json == "{}" {
            return Ok(Vec::new());
        }
        serde_json::from_str(&json).map_err(|e| Error::Pob(format!("gear mods: {e}")))
    }

    /// As [`Engine::gear_mods`], with each group's tier the best a
    /// character of `level` can wear (from an item of any item level),
    /// groups the item has included for a better tier, and the top tier
    /// noted when it needs a higher level.
    pub fn gear_mods_at(&self, level: u32) -> Result<Vec<WornMods>> {
        let json: String = self.call("bd_gear_mods", level)?;
        if json == "{}" {
            return Ok(Vec::new());
        }
        serde_json::from_str(&json).map_err(|e| Error::Pob(format!("gear mods: {e}")))
    }

    /// What the build is made of: worn items, main-tree and ascendancy
    /// nodes.
    pub fn build_parts(&self) -> Result<BuildParts> {
        let json: String = self.call("bd_build_parts", ())?;
        serde_json::from_str(&json).map_err(|e| Error::Pob(format!("build parts: {e}")))
    }

    /// Screens mod swaps on the item in `slot` with PoB's fast calculator
    /// (main skill only: Full DPS is not worked out).
    pub fn screen_gear(&self, slot: &str, swaps: &[ModSwap]) -> Result<Vec<ScreenedSwap>> {
        let list = self.lua.create_table()?;
        for (i, swap) in swaps.iter().enumerate() {
            let t = self.lua.create_table()?;
            t.set("remove", swap.remove.clone())?;
            t.set("add", swap.add.clone())?;
            list.set(i + 1, t)?;
        }
        let out: Vec<Table> = self.call("bd_screen_gear", (slot, list))?;
        out.into_iter()
            .map(|t| {
                Ok(ScreenedSwap {
                    summary: Summary::from_lua(&t.get::<Table>("summary")?)?,
                    raw: t.get("raw")?,
                })
            })
            .collect()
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

    /// Worn mods match PoB's mod table, and a screened swap equals PoB's
    /// full calculation with the swapped item equipped.
    #[test]
    #[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
    fn swaps_screen_as_equipped() {
        let e = engine();
        let original = e.load(&fixture("1B7QzZH4WI31.xml")).unwrap();
        let worn = e.gear_mods().unwrap();
        assert!(!worn.is_empty());
        let matched: usize = worn
            .iter()
            .map(|w| w.mods.iter().filter(|m| m.id.is_some()).count())
            .sum();
        let all: usize = worn.iter().map(|w| w.mods.len()).sum();
        assert!(matched * 10 >= all * 9, "{matched} of {all} mods matched");
        let options: Vec<&ModOption> = worn.iter().flat_map(|w| &w.options).collect();
        let traded = options.iter().filter(|o| !o.trade.is_empty()).count();
        assert!(
            traded * 10 >= options.len() * 7,
            "{traded} of {} options have a trade stat",
            options.len()
        );
        let item = worn
            .iter()
            .find(|w| !w.mods.is_empty() && !w.options.is_empty())
            .unwrap();
        // Several swaps in one screen: each must match its own full
        // calculation, not carry state from the one before.
        let swaps: Vec<ModSwap> = item
            .options
            .iter()
            .take(3)
            .map(|o| ModSwap {
                remove: item.mods[0].lines.clone(),
                add: o.lines.clone(),
            })
            .collect();
        let screened = e.screen_gear(&item.slot, &swaps).unwrap();
        assert_eq!(e.ensure_original().unwrap(), original.xml);
        // The build file stores 14 significant digits.
        let same = |a: f64, b: f64| (a - b).abs() <= b.abs() * 1e-9;
        for s in &screened {
            let (calc, _) = e.with_item(&s.raw, &item.slot).unwrap();
            let exact = Summary::from_stats(&calc.stats);
            assert!(same(s.summary.ehp, exact.ehp));
            assert!(same(s.summary.min_hit, exact.min_hit));
            assert!(same(s.summary.combined_dps, exact.combined_dps));
        }
    }
}
