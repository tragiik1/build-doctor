//! A search string for the game's stash and vendor search, which takes
//! regex: it highlights items with what Path of Building found the build
//! needs (a resistance below its maximum, the skill-level mod worth most).
//!
//! Each pattern was chosen against every mod line in PoB's item data so it
//! catches every way the game writes the stat, including dual resistances
//! ("+15% to Fire and Cold Resistances"). Some unusual lines also match
//! (conditional or minion resistance on uniques and jewels, "Penetrates",
//! "Maximum ... Resistance"); the player reads the item anyway.

use serde::Serialize;

use crate::diagnose::{Diagnosis, Severity};

/// What the vendor search box takes (the stash takes more; this fits both).
pub const MAX_CHARS: usize = 50;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    /// The string to paste, quotes included.
    pub text: String,
    /// What it highlights, in words, most important first.
    pub finds: Vec<String>,
}

/// One thing to search for: its pattern and what it is in words.
struct Piece {
    pattern: String,
    words: String,
}

/// The element's pattern stem: "Lightning" only by its end, which no other
/// resistance shares, to keep the string short.
fn stem(element: &str) -> &'static str {
    match element {
        "Fire" => "fire",
        "Cold" => "cold",
        _ => "ning",
    }
}

/// The search for the build's needs, or none when it needs none of them.
/// `best_level` is the skill-level mod line worth most to the build
/// ("+1 to Level of all Projectile Skills"), when the coach has one.
pub fn search(diagnosis: &Diagnosis, best_level: Option<&str>) -> Option<Search> {
    let needed: Vec<&str> = diagnosis
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Gain)
        .filter_map(|f| f.title.split(" resistance ").next())
        .filter(|e| ["Fire", "Cold", "Lightning", "Chaos"].contains(e))
        .collect();
    let elemental: Vec<&str> = needed.iter().copied().filter(|e| *e != "Chaos").collect();
    let mut pieces = Vec::new();
    if !elemental.is_empty() {
        let stems: Vec<&str> = elemental.iter().map(|e| stem(e)).collect();
        // "fire res" for "+#% to Fire Resistance", "fire and" for
        // "+#% to Fire and Cold Resistances"; the second element of a dual
        // resistance is matched by its own "... res".
        let pattern = if stems.len() == 1 {
            format!("{} (res|and)", stems[0])
        } else {
            format!("({}) (res|and)", stems.join("|"))
        };
        pieces.push(Piece {
            pattern,
            words: format!(
                "{} resistance",
                elemental
                    .iter()
                    .map(|e| e.to_lowercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
        pieces.push(Piece {
            pattern: "ental res".into(),
            words: "all elemental resistances".into(),
        });
    }
    if needed.contains(&"Chaos") {
        pieces.push(Piece {
            pattern: "chaos res".into(),
            words: "chaos resistance".into(),
        });
    }
    if let Some(kind) = best_level.and_then(level_kind) {
        pieces.push(Piece {
            pattern: format!("all {} sk", kind.to_lowercase()),
            words: format!("+ levels to {} skills", kind.to_lowercase()),
        });
    }
    // The most important first; whatever does not fit is left out.
    let mut kept: Vec<&Piece> = Vec::new();
    for piece in &pieces {
        let mut trial: Vec<&str> = kept.iter().map(|p| p.pattern.as_str()).collect();
        trial.push(&piece.pattern);
        if quoted(&trial).chars().count() <= MAX_CHARS {
            kept.push(piece);
        }
    }
    (!kept.is_empty()).then(|| Search {
        text: quoted(&kept.iter().map(|p| p.pattern.as_str()).collect::<Vec<_>>()),
        finds: kept.iter().map(|p| p.words.clone()).collect(),
    })
}

fn quoted(patterns: &[&str]) -> String {
    format!("\"{}\"", patterns.join("|"))
}

/// "Projectile" from "+1 to Level of all Projectile Skills".
fn level_kind(line: &str) -> Option<&str> {
    let rest = line.split("Level of all ").nth(1)?;
    let kind = rest.split(" Skill").next()?.trim();
    (!kind.is_empty()).then_some(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnose::Finding;

    fn needs(elements: &[&str]) -> Diagnosis {
        Diagnosis {
            build: crate::BuildInfo {
                class: "Witch".into(),
                ascendancy: None,
                level: Some(90),
                main_skill: None,
                tree_version: None,
                latest_tree_version: None,
                tree_outdated: false,
                pob_version: "0.23.1".into(),
            },
            findings: elements
                .iter()
                .map(|e| Finding {
                    severity: Severity::Gain,
                    title: format!("{e} resistance 56%, maximum 75%"),
                    detail: None,
                    fix: None,
                    effects: Vec::new(),
                    rolls_on: Vec::new(),
                })
                .collect(),
            levels: Vec::new(),
        }
    }

    /// The game's search, as a case-insensitive regex over the item text.
    fn highlights(search: &Search, item_line: &str) -> bool {
        let pattern = search.text.trim_matches('"');
        regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .unwrap()
            .is_match(item_line)
    }

    #[test]
    fn finds_every_way_a_needed_resistance_is_written() {
        let s = search(&needs(&["Cold", "Lightning"]), None).unwrap();
        assert_eq!(s.text, "\"(cold|ning) (res|and)|ental res\"");
        assert_eq!(
            s.finds,
            ["cold, lightning resistance", "all elemental resistances"]
        );
        for line in [
            "+34% to Cold Resistance",
            "+28% to Lightning Resistance",
            "+15% to Fire and Cold Resistances",
            "+15% to Cold and Chaos Resistances",
            "+12% to Fire and Lightning Resistances",
            "+15% to Lightning and Chaos Resistances",
            "+9% to all Elemental Resistances",
        ] {
            assert!(highlights(&s, line), "{line}");
        }
        for line in [
            "+30% to Fire Resistance",
            "+20% to Chaos Resistance",
            "+80 to maximum Life",
            "Item Class: Rings",
            "+15% to Fire and Chaos Resistances",
        ] {
            assert!(!highlights(&s, line), "{line}");
        }
    }

    #[test]
    fn chaos_and_skill_levels() {
        let s = search(
            &needs(&["Chaos"]),
            Some("+1 to Level of all Projectile Skills"),
        )
        .unwrap();
        assert_eq!(s.text, "\"chaos res|all projectile sk\"");
        assert!(highlights(&s, "+13% to Chaos Resistance"));
        assert!(highlights(&s, "+15% to Lightning and Chaos Resistances"));
        assert!(highlights(&s, "+2 to Level of all Projectile Skills"));
        assert!(!highlights(&s, "+1 to Level of all Spell Skills"));
        // A kind's spell version is a different mod.
        let cold = search(&needs(&[]), Some("+1 to Level of all Cold Skills")).unwrap();
        assert!(highlights(&cold, "+1 to Level of all Cold Skills"));
        assert!(!highlights(&cold, "+1 to Level of all Cold Spell Skills"));
    }

    #[test]
    fn fits_the_vendor_box_and_says_nothing_when_nothing_is_needed() {
        let s = search(
            &needs(&["Fire", "Cold", "Lightning", "Chaos"]),
            Some("+1 to Level of all Lightning Spell Skills"),
        )
        .unwrap();
        assert!(s.text.chars().count() <= MAX_CHARS, "{}", s.text);
        // What does not fit is left out, least important first.
        assert_eq!(s.text, "\"(fire|cold|ning) (res|and)|ental res|chaos res\"");
        assert_eq!(search(&needs(&[]), None), None);
        assert_eq!(
            level_kind("+1 to Level of all Trap Skill Gems"),
            Some("Trap")
        );
    }
}
