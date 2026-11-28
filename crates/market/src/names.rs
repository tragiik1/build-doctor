//! English names for exchange currencies, keyed by GGG's metadata id. The
//! table (`data/names.json`) is read from poe2db.tw's item pages, one id per
//! page, by [`fetch`]. An id missing from it (a currency newer than the
//! table) is shown spelled out from the id itself.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

use crate::{Error, Result};

fn table() -> &'static BTreeMap<String, String> {
    static NAMES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        serde_json::from_str(include_str!("../data/names.json"))
            .expect("the bundled names are valid")
    })
}

/// The currency's name, and whether it came from the table. Levelled gems
/// ("…/SkillGemUncut18") are named after their base ("Uncut Skill Gem
/// (level 18)").
pub fn name(id: &str) -> (String, bool) {
    if let Some(name) = table().get(id) {
        return (name.clone(), true);
    }
    let base = id.trim_end_matches(|c: char| c.is_ascii_digit());
    if id.starts_with("Metadata/Items/Gems/")
        && base.len() < id.len()
        && let Some(name) = table().get(base)
    {
        return (format!("{name} (level {})", &id[base.len()..]), true);
    }
    (spell_out(id), false)
}

/// "Metadata/Items/Currency/OmenOnChaosLowestLevelMod" -> "Omen On Chaos
/// Lowest Level Mod".
fn spell_out(id: &str) -> String {
    let last = id.rsplit('/').next().unwrap_or(id);
    let last = last
        .strip_prefix("Currency")
        .filter(|s| !s.is_empty())
        .unwrap_or(last);
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in last.chars() {
        let boundary = match previous {
            Some(p) => {
                (c.is_uppercase() && !p.is_uppercase())
                    || (c.is_ascii_digit() && !p.is_ascii_digit())
            }
            None => false,
        };
        if boundary {
            out.push(' ');
        }
        out.push(c);
        previous = Some(c);
    }
    out
}

/// Pages on poe2db.tw that list exchange currencies.
pub const LISTINGS: &[&str] = &[
    "Stackable_Currency",
    "Omen",
    "Runes",
    "Essence",
    "Catalysts",
    "Abyss",
    "Soul_Core",
    "Talisman",
    "Lineage_Supports",
];

/// Item pages read directly (one page for every level of the gem).
pub const ITEM_PAGES: &[&str] = &["Uncut_Skill_Gem", "Uncut_Support_Gem", "Uncut_Spirit_Gem"];

/// Reads the table from poe2db.tw: every item linked from `LISTINGS`, its
/// page title and the metadata id on its page. One request every 1.5 s.
pub fn fetch(progress: &dyn Fn(String)) -> Result<BTreeMap<String, String>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(concat!(
            "build-doctor/",
            env!("CARGO_PKG_VERSION"),
            " (github.com/tragiik1/build-doctor)"
        ))
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let get = |page: &str| -> Result<String> {
        std::thread::sleep(Duration::from_millis(1500));
        agent
            .get(&format!("https://poe2db.tw/us/{page}"))
            .call()
            .map_err(|e| Error::Network(format!("poe2db.tw/{page}: {e}")))?
            .into_body()
            .read_to_string()
            .map_err(|e| Error::Network(format!("poe2db.tw/{page}: {e}")))
    };
    let mut pages = std::collections::BTreeSet::new();
    for listing in LISTINGS {
        let html = get(listing)?;
        let found = item_links(&html);
        progress(format!("{listing}: {} items", found.len()));
        pages.extend(found);
    }
    pages.extend(ITEM_PAGES.iter().map(|p| (*p).to_owned()));
    let mut names = BTreeMap::new();
    for page in pages {
        let html = match get(&page) {
            Ok(html) => html,
            Err(e) => {
                progress(format!("skipped {page}: {e}"));
                continue;
            }
        };
        if let (Some(id), Some(title)) = (metadata_id(&html), page_title(&html)) {
            names.insert(id, title);
        }
    }
    progress(format!("{} names", names.len()));
    Ok(names)
}

/// Item pages linked from a listing: `<a class="item_currency …"`,
/// `whiteitem`, `gemitem` or `gem_<colour>` anchors, with a relative `href`
/// (`Name` or `/us/Name`).
fn item_links(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tag in html.split("<a ").skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let class = attribute(tag, "class").unwrap_or_default();
        let item = class.split_whitespace().any(|w| {
            ["item_currency", "whiteitem", "gemitem"].contains(&w) || w.starts_with("gem_")
        });
        let href = attribute(tag, "href").map(|h| h.trim_start_matches("/us/").to_owned());
        if let (true, Some(href)) = (item, href)
            && !href.is_empty()
            && !href.contains(['/', '#', '?', ':'])
        {
            out.push(href);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_owned())
}

fn metadata_id(html: &str) -> Option<String> {
    let start = html.find("Metadata/Items/")?;
    let id: String = html[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '/')
        .collect();
    Some(id)
}

fn page_title(html: &str) -> Option<String> {
    let start = html.find("<title>")? + "<title>".len();
    let title = &html[start..];
    let end = title.find(" - ").or_else(|| title.find('<'))?;
    Some(
        title[..end]
            .trim()
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_table_or_spelled_out() {
        assert_eq!(
            name("Metadata/Items/Currency/CurrencyModValues"),
            ("Divine Orb".into(), true)
        );
        assert_eq!(
            name("Metadata/Items/Currency/OmenOnChaosLowestLevelMod2"),
            ("Omen On Chaos Lowest Level Mod 2".into(), false)
        );
        assert_eq!(
            spell_out("Metadata/Items/Currency/CurrencyEssenceSpeed"),
            "Essence Speed"
        );
    }

    #[test]
    fn reads_poe2db_pages() {
        let listing = r#"<a class="item_currency StackableCurrency" data-hover="x" href="Chaos_Orb"><img></a>
            <a class="whiteitem Omen" href="Omen_of_Light">Omen</a><a href="/us/Other">x</a>
            <a class="gem_blue" data-hover="y" href="/us/Diallas_Desire">Dialla's Desire</a>
            <a class="WorldAreas" href="Atziris_Temple">area</a>
            <a class="item_currency" href="Chaos_Orb">again</a>"#;
        assert_eq!(
            item_links(listing),
            ["Chaos_Orb", "Diallas_Desire", "Omen_of_Light"]
        );
        let page = r#"<html><title>Hinekora&#39;s Lock - PoE2DB, Path of Exile Wiki us</title>
            <td>Metadata/Items/Currency/CurrencyHinekorasLock</td>"#;
        assert_eq!(
            metadata_id(page).as_deref(),
            Some("Metadata/Items/Currency/CurrencyHinekorasLock")
        );
        assert_eq!(page_title(page).as_deref(), Some("Hinekora's Lock"));
    }
}
