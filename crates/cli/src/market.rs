//! `mirrorbound-cli market`: what currency trades for now, and what it did from this
//! day of past leagues on. `mirrorbound-cli market-study`: measures the past leagues
//! again from GGG's exchange history.

use std::path::Path;
use std::process::ExitCode;

use market::{Exchange, Live, Profile, Timing, Verdict};

use crate::AnyResult;

pub fn run(
    data: &Path,
    league: Option<&str>,
    day: Option<usize>,
    json: bool,
) -> AnyResult<ExitCode> {
    let profile = Profile::bundled();
    let snapshot = match day {
        Some(_) => None,
        None => Some(Live::new(Exchange::new(), Some(data.join("market"))).snapshot(league)?),
    };
    let view = market::view(profile, snapshot, day);
    if json {
        println!("{}", serde_json::to_string_pretty(&view)?);
        return Ok(ExitCode::SUCCESS);
    }
    match &view.snapshot {
        Some(s) => {
            println!("{}, day {} of the league.", s.league, s.day);
            println!(
                "Prices: volume-weighted, from the last {} hours of trades on the Currency Exchange.",
                (s.to - s.from) / 3600
            );
        }
        None => println!("Day {} of a league, from past leagues.", view.pattern_day),
    }
    for g in &view.gauges {
        let past: Vec<String> = g.past.iter().map(|(l, v)| format!("{l} {v:.0}")).collect();
        println!(
            "{}: now {}; on day {} of past leagues: {}.",
            g.label,
            g.now.map_or("not traded".into(), |v| format!("{v:.0}")),
            g.day,
            if past.is_empty() {
                "no data".into()
            } else {
                past.join(", ")
            }
        );
    }
    if view
        .snapshot
        .as_ref()
        .is_some_and(|s| s.day > view.rule_days)
    {
        println!(
            "No rules this late: rules are given up to day {}; tested on past leagues left out of the data, later ones were barely better than a guess.",
            view.rule_days
        );
    }
    if let Some(a) = &view.accuracy {
        println!(
            "Tested: on each past league left out in turn, the rules from day {} were right {:.0}% of the time over the next week ({} rules), against {:.0}% for the best naive guess.",
            a.day,
            a.right * 100.0,
            a.rules,
            a.naive * 100.0
        );
    }
    if let Some(m) = &view.moves {
        println!();
        println!(
            "Day {}: what to do with your currency (the {} currencies traded most)",
            m.day,
            market::LIQUID
        );
        for (title, list) in [
            ("  Convert away from", &m.sell),
            ("  Keep, or buy", &m.keep),
        ] {
            println!("{title}");
            for t in list {
                let p = rule(t);
                println!(
                    "    {:+5.0}% by day {:<2}  {}",
                    p.median * 100.0,
                    p.to_day,
                    t.name
                );
            }
        }
        if let Some(a) = &m.accuracy {
            println!(
                "  Tested on these: right {:.0}% of the time over the next week ({} rules), against {:.0}% for the best naive guess.",
                a.right * 100.0,
                a.rules,
                a.naive * 100.0
            );
        }
        println!();
    }
    println!(
        "History: {} (measured {}).",
        view.history.join(", "),
        view.generated
    );
    for (verdict, title) in [
        (Verdict::Falls, "Usually loses value from here: sell early"),
        (
            Verdict::Rises,
            "Usually gains value from here: hold, or buy early",
        ),
    ] {
        // Most traded first: the currencies a player is likely to hold.
        let mut list: Vec<&Timing> = view
            .timings
            .iter()
            .filter(|t| rule(t).verdict == verdict)
            .collect();
        list.sort_by(|a, b| b.traded_first_week.total_cmp(&a.traded_first_week));
        if list.is_empty() {
            continue;
        }
        println!();
        println!("{title}");
        for t in list.iter().take(25) {
            let p = rule(t);
            let price = t
                .now
                .map(|n| format!("  now {}", money(n.divines, view.exalted_per_divine)))
                .unwrap_or_default();
            println!(
                "  {:+5.0}% by day {:<2}  {} of {} leagues  {}{}",
                p.median * 100.0,
                p.to_day,
                p.agree,
                p.leagues,
                t.name,
                price
            );
        }
        if list.len() > 25 {
            println!("  … and {} more (--json lists all)", list.len() - 25);
        }
    }
    println!();
    println!(
        "Changes are in Divine Orbs: the median over past leagues from day {}.",
        view.pattern_day
    );
    Ok(ExitCode::SUCCESS)
}

/// The pattern a timing is listed by: the week ahead when it is reliable,
/// otherwise the rest of the days measured.
fn rule(t: &Timing) -> &market::Pattern {
    if t.week.verdict != Verdict::Unclear {
        &t.week
    } else {
        t.later.as_ref().unwrap_or(&t.week)
    }
}

/// A price in Divines, with Exalted for small amounts.
fn money(divines: f64, ex_per_div: Option<f64>) -> String {
    match ex_per_div {
        Some(rate) if divines < 1.0 => format!("{:.1} ex ({divines:.3} div)", divines * rate),
        _ => format!("{divines:.2} div"),
    }
}

pub fn study(out: &Path, names: bool, history: bool) -> AnyResult<ExitCode> {
    std::fs::create_dir_all(out)?;
    let progress = |line: String| eprintln!("{line}");
    if names {
        let table = market::names::fetch(&progress)?;
        std::fs::write(
            out.join("names.json"),
            serde_json::to_string_pretty(&table)?,
        )?;
    }
    if !history {
        return Ok(ExitCode::SUCCESS);
    }
    let profile = market::study::run(&Exchange::new(), &progress)?;
    std::fs::write(
        out.join("league_start.json"),
        serde_json::to_string(&profile)?,
    )?;
    eprintln!(
        "Wrote {} currencies over {} leagues to {}",
        profile.prices.len(),
        profile.leagues.len(),
        out.join("league_start.json").display()
    );
    Ok(ExitCode::SUCCESS)
}
