//! `mirrorbound-cli fixes`: what to change on the character, in order.

use std::path::Path;
use std::process::ExitCode;

use analysis::fixes::{CostTag, Fix, FixOptions};
use market::{Exchange, Live};

use crate::AnyResult;

pub fn run(
    pool: &pob::Pool,
    xml: &str,
    data: &Path,
    league: Option<String>,
    tree: bool,
    offline: bool,
    json: bool,
) -> AnyResult<ExitCode> {
    let prices = if offline {
        Default::default()
    } else {
        match Live::new(Exchange::new(), Some(data.join("market"))).snapshot(league.as_deref()) {
            Ok(s) => s.prices.into_iter().map(|(k, p)| (k, p.divines)).collect(),
            Err(err) => {
                eprintln!("No exchange prices: {err}");
                Default::default()
            }
        }
    };
    let options = FixOptions {
        prices,
        league,
        tree,
    };
    let started = std::time::Instant::now();
    let found = analysis::fixes(pool, xml, &options, &|phase| {
        eprintln!("{:5.1} s  {phase}…", started.elapsed().as_secs_f64())
    })?;
    if json {
        println!("{}", serde_json::to_string_pretty(&found)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("{}", found.build.describe());
    if found.guide {
        println!(
            "This looks like a guide file with every option on; results assume you run all of it."
        );
    }
    println!("{}", found.problem);
    println!("{}", found.score_rule);
    if found.fixes.is_empty() {
        println!(
            "\nNo change PoB measured scores {}% or more.",
            analysis::fixes::MIN_SCORE
        );
    } else {
        println!("\nDo these in this order:");
    }
    for (i, f) in found.fixes.iter().enumerate() {
        print_fix(i + 1, f);
    }
    for line in &found.rejected {
        println!("\nLeft out: {line}");
    }
    for line in &found.unfixed {
        println!("\nNot fixed: {line}");
    }
    println!(
        "\n{} changes screened, {} measured in full, {:.1} s{}.",
        found.screened,
        found.confirmed,
        found.seconds,
        if found.tree_searched {
            ", passive tree searched"
        } else {
            ""
        }
    );
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn print_fix(n: usize, f: &Fix) {
    let cost = match f.cost.tag {
        CostTag::Free => "free".to_owned(),
        CostTag::Gold => "gold (respec)".to_owned(),
        CostTag::Currency => match (&f.cost.item, f.cost.divines) {
            (Some(item), Some(d)) => format!("{item}, {d:.3} div each"),
            (Some(item), None) => format!("{item}, no exchange price"),
            _ => "currency".to_owned(),
        },
        CostTag::Trade => format!(
            "trade{}",
            f.cost
                .item
                .as_ref()
                .map_or(String::new(), |i| format!(" ({i})"))
        ),
        CostTag::Farm => "farm".to_owned(),
    };
    println!(
        "\n{n}. {}\n   Where: {}\n   Gets: {:+.1}% damage, {:+.1}% defence (score {:.1})\n   Costs: {cost}",
        f.action, f.place, f.damage_pct, f.defence_pct, f.score
    );
    if let Some(lose) = &f.lose {
        println!("   Gives up: {lose}");
    }
    for c in &f.choices {
        println!(
            "     {}: {} Spirit, {:+.1}% damage, {:+.1}% defence",
            c.skill, c.spirit, c.damage_pct, c.defence_pct
        );
    }
    if !f.also.is_empty() {
        println!("   Same gain on: {}", f.also.join(", "));
    }
    if let Some(r) = &f.resolves {
        println!("   Fixes: {r}");
    }
    if let Some(c) = &f.caution {
        println!("   Check: {c}");
    }
    if let Some(d) = &f.depends {
        println!("   Condition: {d}");
    }
    if let Some(url) = &f.trade_url {
        println!("   Search: {url}");
    }
    println!("   Working: {}", f.working.change);
}
