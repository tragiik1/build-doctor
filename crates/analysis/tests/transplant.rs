//! Compared with top players, proved on a real build: a weaker copy of a
//! played character compared with the original must find each piece taken
//! out and rank it near the top, and nothing above the character's level
//! may show outside "later".
//!
//! These need a PoB2 install: set `MIRRORBOUND_POB_DIR` and run with
//! `--include-ignored`.

use analysis::fixes::FixKind;
use analysis::transplant::{Transplant, TransplantOptions, Upgrade};
use pob::{Engine, GemChange, Install, ModSwap, Pool, Summary};

fn pool() -> Pool {
    let dir = std::env::var("MIRRORBOUND_POB_DIR")
        .expect("MIRRORBOUND_POB_DIR must point at a PoB2 install");
    Pool::new(&Install::open(dir).unwrap(), 4).unwrap()
}

fn fixture(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// A played character, the reference its weaker copy is compared with.
const CLEAN: &str = "characters/oracle-grim-pillars.xml";

/// Runs `f` in one engine loaded with `xml`.
fn step<T: Send + 'static>(
    pool: &Pool,
    xml: &str,
    f: impl Fn(&Engine) -> pob::Result<T> + Send + Sync + 'static,
) -> T {
    pool.map(xml, None, vec![()], move |e, ()| f(e))
        .unwrap()
        .pop()
        .unwrap()
}

fn damage(s: &Summary) -> f64 {
    s.combined_dps + s.minion_dps + s.hit_dps
}

/// What was taken out of the clean build, and the weaker copy.
struct Weaker {
    xml: String,
    /// The support taken out of the main skill.
    support: String,
    /// The notable refunded for a path that does nothing.
    notable: String,
    /// The slot whose mod was put down to a lower tier.
    slot: String,
}

fn weaken(pool: &Pool, clean: &str) -> Weaker {
    // The support that does the most, swapped for the weakest that still
    // does something.
    let (xml, support) = step(pool, clean, |e| {
        let groups = e.gem_groups()?;
        let main = groups.iter().find(|g| g.main).expect("a main skill group");
        let keys = ["CombinedDPS", "TotalDPS", "Minion.CombinedDPS"];
        let dmg = |o: &pob::Outputs| {
            let c = o.get("CombinedDPS").copied().unwrap_or(0.0)
                + o.get("Minion.CombinedDPS").copied().unwrap_or(0.0);
            if c > 0.0 {
                c
            } else {
                o.get("TotalDPS").copied().unwrap_or(0.0)
            }
        };
        let supports: Vec<&pob::Gem> = main
            .gems
            .iter()
            .filter(|g| g.support && g.enabled)
            .collect();
        let mut best = (f64::MAX, supports[0]);
        for s in &supports {
            let off = e.screen_gems(main.index, s.index, &[pob::SCREEN_OFF], &keys)?;
            let v = dmg(&off[pob::SCREEN_OFF]);
            if v < best.0 {
                best = (v, s);
            }
        }
        let used: Vec<&str> = main.gems.iter().filter_map(|g| g.id.as_deref()).collect();
        let ids: Vec<&str> = main
            .supportable
            .iter()
            .map(String::as_str)
            .filter(|id| !used.contains(id))
            .collect();
        let screened = e.screen_gems(main.index, best.1.index, &ids, &keys)?;
        let (weak, _) = screened
            .iter()
            .filter(|(_, o)| dmg(o) >= best.0)
            .min_by(|a, b| dmg(a.1).total_cmp(&dmg(b.1)))
            .expect("a support to screen");
        let (calc, _, _) = e.with_gems(
            &[GemChange::Gem {
                group: main.index,
                gem: best.1.index,
                id: weak.clone(),
            }],
            &[],
        )?;
        Ok((calc.xml, best.1.name.clone()))
    });

    // A notable the build uses refunded for a path of the same points that
    // does nothing for it.
    let (xml, notable) = step(pool, &xml, |e| {
        let screen = e.tree_screen(6, 0, 1)?;
        let base = (
            damage(&screen.base),
            screen.base.ehp.min(screen.base.min_hit),
        );
        let loss = |s: &Summary| {
            (base.0 - damage(s)) / base.0.max(1.0)
                + (base.1 - s.ehp.min(s.min_hit)) / base.1.max(1.0)
        };
        let remove = screen
            .removes
            .iter()
            .filter(|o| o.node.kind == "Notable" && o.cost <= 3)
            .max_by(|a, b| loss(&a.screened).total_cmp(&loss(&b.screened)))
            .expect("a notable to remove");
        let add = screen
            .adds
            .iter()
            .filter(|o| o.cost == remove.cost)
            .min_by(|a, b| loss(&a.screened).abs().total_cmp(&loss(&b.screened).abs()))
            .expect("a dead path of the same points");
        let trial = e.try_tree(&remove.nodes, &add.nodes)?;
        Ok((trial.calc.xml, remove.node.name.clone()))
    });

    // The gear mod worth the most put down to the best tier a level 30
    // character could wear.
    let (xml, slot) = step(pool, &xml, |e| {
        let gear = e.gear_mods()?;
        let low = e.gear_mods_at(30)?;
        let mut picks = Vec::new();
        for w in &gear {
            let Some(l) = low.iter().find(|l| l.slot == w.slot) else {
                continue;
            };
            for m in &w.mods {
                let lower = l.options.iter().find(|o| {
                    o.have
                        && !o.only_later
                        && Some(&o.group) == m.group.as_ref()
                        && m.tier_level.is_some_and(|t| o.level < t)
                });
                if let Some(o) = lower {
                    picks.push((
                        w.slot.clone(),
                        ModSwap {
                            remove: m.lines.clone(),
                            add: o.lines.clone(),
                        },
                    ));
                }
            }
        }
        let mut best: Option<(f64, String, String)> = None;
        for (slot, swap) in picks {
            let s = e.screen_gear(&slot, &[swap])?.remove(0);
            let after = s.summary;
            let lost = -(damage(&after) + after.ehp.min(after.min_hit));
            if best.as_ref().is_none_or(|b| lost > b.0) {
                best = Some((lost, slot, s.raw));
            }
        }
        let (_, slot, raw) = best.expect("a gear mod with a lower tier");
        let (calc, _) = e.with_item(&raw, &slot)?;
        Ok((calc.xml, slot))
    });

    Weaker {
        xml,
        support,
        notable,
        slot,
    }
}

fn compare(pool: &Pool, xml: &str, references: &[(&str, &str)]) -> analysis::Result<Transplant> {
    let refs: Vec<(String, String)> = references
        .iter()
        .map(|(s, x)| (s.to_string(), x.to_string()))
        .collect();
    analysis::transplant(pool, xml, &refs, &TransplantOptions::default(), &|_| {})
}

fn top3(found: &Transplant, name: &str, hit: impl Fn(&Upgrade) -> bool) {
    let shown: Vec<&str> = found.now.iter().map(|u| u.fix.action.as_str()).collect();
    assert!(
        found.now.iter().take(3).any(hit),
        "{name}: not in the top 3 of {shown:#?}"
    );
}

/// The character's level set in the build file.
fn at_level(xml: &str, level: u32) -> String {
    let start = xml.find("<Build ").expect("a Build element");
    let at = start + xml[start..].find(" level=\"").expect("a level") + 8;
    let end = at + xml[at..].find('"').unwrap();
    format!("{}{level}{}", &xml[..at], &xml[end..])
}

#[test]
#[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
fn weaker_copy_finds_what_was_taken_out() {
    let pool = pool();
    let clean = fixture(CLEAN);
    let w = weaken(&pool, &clean);
    if let Ok(dir) = std::env::var("MIRRORBOUND_PLANTS_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("weaker.xml"), &w.xml).unwrap();
    }
    let found = compare(&pool, &w.xml, &[("original", &clean)]).unwrap();

    top3(&found, "support taken out", |u| {
        u.fix.kind == FixKind::Support && u.fix.action.contains(w.support.as_str())
    });
    top3(&found, "notable refunded", |u| {
        u.fix.kind == FixKind::Tree && u.fix.action.contains(w.notable.as_str())
    });
    top3(&found, "gear mod downgraded", |u| {
        u.fix.kind == FixKind::Gear && u.fix.place == format!("{} slot", w.slot)
    });
    for u in found.now.iter().chain(&found.later) {
        assert_eq!(u.count, 1, "{}: one reference build", u.fix.action);
        assert!(u.fix.score >= analysis::fixes::MIN_SCORE);
    }
}

#[test]
#[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
fn nothing_above_the_level_outside_later() {
    let pool = pool();
    let clean = fixture(CLEAN);
    let w = weaken(&pool, &clean);
    for level in [30, 55] {
        let xml = at_level(&w.xml, level);
        let found = compare(&pool, &xml, &[("original", &clean)]).unwrap();
        assert_eq!(found.build.level, Some(level));
        for u in found.now.iter().chain(&found.one_off) {
            assert!(
                u.req_level <= level && u.needs_level.is_none(),
                "level {level}: {} needs level {} but is shown as usable now",
                u.fix.action,
                u.req_level
            );
        }
        for u in &found.later {
            assert!(
                u.needs_level.is_some_and(|l| l > level && l == u.req_level),
                "level {level}: {} is under later without a level above {level}",
                u.fix.action
            );
        }
        assert!(
            !found.later.is_empty(),
            "level {level}: the original's higher tiers should show under later"
        );
    }
}

#[test]
#[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
fn other_skill_or_ascendancy_is_refused() {
    let pool = pool();
    let clean = fixture(CLEAN);
    let other = fixture("builds/1B7QzZH4WI31.xml");
    let err = compare(&pool, &clean, &[("other", &other)]).unwrap_err();
    assert!(err.to_string().contains("not compared"), "{err}");

    let found = compare(&pool, &clean, &[("same", &clean), ("other", &other)]).unwrap();
    assert_eq!(found.references.len(), 1);
    assert_eq!(found.refused.len(), 1);
    assert!(found.refused[0].starts_with("other: not compared"));
}
