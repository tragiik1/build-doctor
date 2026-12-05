//! `mirrorbound-cli transplant`: the build compared with reference builds
//! of the same main skill and ascendancy, every difference measured in it.

use std::path::Path;
use std::process::ExitCode;

use analysis::transplant::{TransplantOptions, Upgrade};
use market::{Exchange, Live};

use crate::AnyResult;
use crate::fixes::print_fix;

pub fn run(
    pool: &pob::Pool,
    xml: &str,
    references: &[String],
    data: &Path,
    league: Option<String>,
    offline: bool,
    json: bool,
) -> AnyResult<ExitCode> {
    let mut refs = Vec::new();
    for r in references {
        refs.push((r.clone(), pob::input::read_build(r)?));
    }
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
    let options = TransplantOptions { prices, league };
    let started = std::time::Instant::now();
    let found = analysis::transplant(pool, xml, &refs, &options, &|phase| {
        eprintln!("{:5.1} s  {phase}…", started.elapsed().as_secs_f64())
    })?;
    if json {
        println!("{}", serde_json::to_string_pretty(&found)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("{}", found.build.describe());
    println!(
        "Compared with {} reference build{}.",
        found.references.len(),
        if found.references.len() == 1 { "" } else { "s" }
    );
    for line in &found.refused {
        println!("{line}");
    }
    println!("{}", found.score_rule);
    let of = found.references.len();
    let list = |title: &str, items: &[Upgrade]| {
        if items.is_empty() {
            return;
        }
        println!("\n{title}");
        for (i, u) in items.iter().enumerate() {
            print_fix(i + 1, &u.fix);
            match u.needs_level {
                Some(l) => println!("   Has it: {} of {of}; needs level {l}", u.count),
                None => println!("   Has it: {} of {of}", u.count),
            }
        }
    };
    if found.now.is_empty() {
        println!(
            "\nNo difference PoB measured scores {}% or more at your level.",
            analysis::fixes::MIN_SCORE
        );
    }
    list("Usable now:", &found.now);
    list("Only one reference build has these:", &found.one_off);
    list("Later:", &found.later);
    if !found.unmeasured.is_empty() {
        println!("\nPopular, not measured (PoB gives these no value in your build):");
        for u in &found.unmeasured {
            println!("  {} ({} of {of})", u.what, u.count);
        }
    }
    println!(
        "\n{} changes screened, {} measured in full, {:.1} s.",
        found.screened, found.confirmed, found.seconds
    );
    Ok(ExitCode::SUCCESS)
}
