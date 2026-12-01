//! `mirrorbound-cli audit`: redoes every what-if from an edited build file in fresh
//! engines and shows whether each number matches what Mirrorbound shows.

use std::process::ExitCode;

use crate::AnyResult;
use crate::check::format_number;

pub fn run(audit: &analysis::Audit, verbose: bool) -> AnyResult<ExitCode> {
    println!("{}", audit.build.describe());
    println!("PoB2 {}", audit.build.pob_version);
    println!();
    for check in &audit.checks {
        let wrong: Vec<_> = check.numbers.iter().filter(|n| !n.matches()).collect();
        let mark = if wrong.is_empty() { "same" } else { "DIFFERS" };
        println!("{mark:<8} {} ({} numbers)", check.what, check.numbers.len());
        for n in &check.numbers {
            if verbose || !n.matches() {
                let fresh = n.fresh.map_or_else(|| "none".to_owned(), format_number);
                println!(
                    "{:<8}   {}: shown {}, from the file {}",
                    "",
                    n.label,
                    format_number(n.shown),
                    fresh
                );
            }
        }
    }
    for what in &audit.not_saveable {
        println!(
            "{:<8} {what}: no build file can switch this off, so it is not redone",
            "skipped"
        );
    }
    let (numbers, wrong) = audit.counts();
    println!();
    if wrong == 0 {
        println!(
            "All {numbers} numbers in {} what-ifs are exactly what PoB calculates from the edited build file.",
            audit.checks.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        println!(
            "{wrong} of {numbers} numbers differ from PoB's calculation of the edited build file."
        );
        Ok(ExitCode::FAILURE)
    }
}
