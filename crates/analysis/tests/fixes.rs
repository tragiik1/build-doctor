//! The Build page's fixes, proved on real builds: mistakes planted in one
//! clean played character must come back as top-3 fixes, and every fix
//! carries PoB's measured before and after.
//!
//! These need a PoB2 install: set `MIRRORBOUND_POB_DIR` and run with
//! `--include-ignored`.

use analysis::fixes::{Fix, FixKind, FixOptions, Fixes};
use pob::{GemChange, Install, ModSwap, Pool, Summary};

fn pool() -> Pool {
    let dir = std::env::var("MIRRORBOUND_POB_DIR")
        .expect("MIRRORBOUND_POB_DIR must point at a PoB2 install");
    Pool::new(&Install::open(dir).unwrap(), 4).unwrap()
}

fn fixture(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// The clean build every mistake is planted in: a played character.
const CLEAN: &str = "characters/oracle-grim-pillars.xml";

fn run(pool: &Pool, xml: &str, tree: bool) -> Fixes {
    analysis::fixes(
        pool,
        xml,
        &FixOptions {
            tree,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap()
}

fn top3(found: &Fixes, name: &str, hit: impl Fn(&Fix) -> bool) {
    let shown: Vec<String> = found
        .fixes
        .iter()
        .take(3)
        .map(|f| f.action.clone())
        .collect();
    assert!(
        found.fixes.iter().take(3).any(hit),
        "{name}: not in the top 3 fixes {shown:#?} (all: {:#?})",
        found.fixes.iter().map(|f| &f.action).collect::<Vec<_>>()
    );
}

/// What a planted mistake needs from the clean build, read in one engine.
struct Plants {
    low_gem: (String, String),
    wrong_support: (String, String),
    uncapped: (String, String),
    bad_armour: String,
    dead_path: (String, String),
}

fn plant(pool: &Pool, xml: &str) -> Plants {
    pool.map(xml, None, vec![()], |e, ()| {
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

        // The main skill's gem five levels low.
        let skill = e.identity()?.main_skill.expect("a main skill");
        let gem = main
            .gems
            .iter()
            .find(|g| !g.support && g.enabled && g.name == skill && g.level.unwrap_or(0) > 5)
            .expect("the main skill's gem");
        let (calc, _, _) = e.with_gems(
            &[GemChange::Level {
                group: main.index,
                gem: gem.index,
                value: gem.level.unwrap() - 5,
            }],
            &[],
        )?;
        let low_gem = (calc.xml, gem.name.clone());

        // The support that does the most swapped for one that does nothing.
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
        // Weak, not broken: at least what the empty socket gives.
        let (useless, _) = screened
            .iter()
            .filter(|(_, o)| dmg(o) >= best.0)
            .min_by(|a, b| dmg(a.1).total_cmp(&dmg(b.1)))
            .expect("a support to screen");
        let (calc, _, _) = e.with_gems(
            &[GemChange::Gem {
                group: main.index,
                gem: best.1.index,
                id: useless.clone(),
            }],
            &[],
        )?;
        let name = e
            .support_info(&[useless.as_str()])?
            .get(useless.as_str())
            .map_or(useless.clone(), |s| s.name.clone());
        let wrong_support = (calc.xml, name);

        // A resistance line taken off, leaving it below the cap.
        let gear = e.gear_mods()?;
        let (slot, line, element) = gear
            .iter()
            .flat_map(|w| w.mods.iter().map(move |m| (w, m)))
            .find_map(|(w, m)| {
                ["Fire", "Cold", "Lightning"]
                    .iter()
                    .find(|el| {
                        m.text
                            .iter()
                            .any(|t| t.contains(&format!("{el} Resistance")))
                    })
                    .map(|el| (w.slot.clone(), m.lines.clone(), el.to_string()))
            })
            .expect("a resistance mod");
        let raw = e
            .screen_gear(
                &slot,
                &[ModSwap {
                    remove: line,
                    add: Vec::new(),
                }],
            )?
            .remove(0)
            .raw;
        let (calc, _) = e.with_item(&raw, &slot)?;
        let uncapped = (calc.xml, element);

        // A body armour stripped of its prefixes (its life and defences).
        let armour = gear
            .iter()
            .find(|w| w.slot == "Body Armour")
            .expect("a rare body armour");
        let prefixes: Vec<usize> = armour
            .mods
            .iter()
            .filter(|m| m.kind.as_deref() == Some("Prefix"))
            .flat_map(|m| m.lines.clone())
            .collect();
        let raw = e
            .screen_gear(
                "Body Armour",
                &[ModSwap {
                    remove: prefixes,
                    add: Vec::new(),
                }],
            )?
            .remove(0)
            .raw;
        let (calc, _) = e.with_item(&raw, "Body Armour")?;
        let bad_armour = calc.xml;

        // A notable the build uses swapped for a path of the same points
        // that does nothing for it.
        let screen = e.tree_screen(6, 0, 1)?;
        let score = |s: &Summary| {
            (
                s.combined_dps + s.minion_dps + s.hit_dps,
                s.ehp.min(s.min_hit),
            )
        };
        let base = score(&screen.base);
        let loss = |s: &Summary| {
            let (d, h) = score(s);
            (base.0 - d) / base.0.max(1.0) + (base.1 - h) / base.1.max(1.0)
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
        let dead_path = (trial.calc.xml, remove.node.name.clone());

        Ok(Plants {
            low_gem,
            wrong_support,
            uncapped,
            bad_armour,
            dead_path,
        })
    })
    .unwrap()
    .pop()
    .unwrap()
}

#[test]
#[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
fn planted_mistakes_are_top_three_fixes() {
    let pool = pool();
    let p = plant(&pool, &fixture(CLEAN));
    // For a look at a failure: the planted builds as files.
    if let Ok(dir) = std::env::var("MIRRORBOUND_PLANTS_DIR") {
        let dir = std::path::Path::new(&dir);
        for (name, xml) in [
            ("low-gem", &p.low_gem.0),
            ("wrong-support", &p.wrong_support.0),
            ("uncapped", &p.uncapped.0),
            ("bad-armour", &p.bad_armour),
            ("dead-path", &p.dead_path.0),
        ] {
            std::fs::write(dir.join(format!("{name}.xml")), xml).unwrap();
        }
    }

    let (xml, gem) = &p.low_gem;
    top3(&run(&pool, xml, false), "skill gem 5 levels low", |f| {
        f.kind == FixKind::GemLevel && f.action.contains(gem.as_str())
    });

    let (xml, support) = &p.wrong_support;
    top3(&run(&pool, xml, false), "wrong support", |f| {
        f.kind == FixKind::Support && f.lose.as_deref() == Some(support.as_str())
    });

    let (xml, element) = &p.uncapped;
    top3(&run(&pool, xml, false), "uncapped resistance", |f| {
        f.kind == FixKind::Resistance
            && f.problem.as_deref() == Some(format!("{element} Resistance").as_str())
    });

    top3(&run(&pool, &p.bad_armour, false), "bad body armour", |f| {
        f.place == "Body Armour slot"
    });

    let (xml, node) = &p.dead_path;
    top3(&run(&pool, xml, true), "dead node path", |f| {
        f.kind == FixKind::Tree && f.action.contains(node.as_str())
    });
}

/// Every fix on the page is a PoB measurement: its numbers are the ones in
/// its working, the before is the build's own, and the change did something.
#[test]
#[ignore = "needs a PoB2 install in MIRRORBOUND_POB_DIR"]
fn every_fix_is_measured() {
    let pool = pool();
    for path in [
        CLEAN,
        "builds/1B7QzZH4WI31.xml",
        "builds/MEY40cJToiDI.xml",
        "builds/RPK1kGgJDz_l.xml",
    ] {
        let found = run(&pool, &fixture(path), false);
        for f in &found.fixes {
            let w = &f.working;
            assert_eq!(w.before, found.before, "{path}: {}", f.action);
            assert_ne!(w.after, w.before, "{path}: {} changed nothing", f.action);
            assert!(!w.change.is_empty() && !w.pob_version.is_empty());
            let damage = |s: &Summary| match found.damage_label {
                "DPS" => s.combined_dps + s.minion_dps,
                _ => s.hit_dps,
            };
            let defence = |s: &Summary| s.ehp.min(s.min_hit);
            let d = analysis::pct(damage(&w.before), damage(&w.after));
            let e = analysis::pct(defence(&w.before), defence(&w.after));
            assert!(
                (f.damage_pct - d).abs() < 1e-9 && (f.defence_pct - e).abs() < 1e-9,
                "{path}: {}",
                f.action
            );
        }
    }
}
