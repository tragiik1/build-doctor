//! `mirrorbound-cli`: Mirrorbound: Path of Exile 2 profit and builds, every number from Path of Building.

mod ask;
mod audit;
mod check;
mod coach;
mod conditions;
mod diagnose;
mod fixes;
mod fixtures;
mod gear;
mod item;
mod market;
mod realistic;
mod todo;
mod transplant;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use pob::PINNED_VERSION as PINNED_POB;

#[derive(Debug, Parser)]
#[command(
    name = "mirrorbound-cli",
    version,
    about = "Mirrorbound: Path of Exile 2 profit and builds, every number from Path of Building"
)]
struct Cli {
    /// Where PoB installs and caches live. Defaults to the `data` folder
    /// next to the program when there is one, else the platform data
    /// directory (%LOCALAPPDATA%\mirrorbound on Windows).
    #[arg(long, global = true, env = "MIRRORBOUND_DATA_DIR")]
    data_dir: Option<PathBuf>,

    /// Print check, diagnose, item, realistic and todo results as JSON instead of text.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Manage the Path of Building engine.
    #[command(subcommand)]
    Engine(EngineCommand),

    /// Calculate a build and compare PoB's fresh numbers with the ones saved
    /// in the build.
    Check {
        /// A PoB code, a path to a code or XML file, or a pobb.in /
        /// poe.ninja / maxroll / poe2db build link.
        build: String,
        /// PoB version to calculate with.
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        /// List every stat, not just the summary.
        #[arg(long)]
        all: bool,
    },

    /// Ask the AI coach about the build. Needs your Anthropic API key in
    /// ANTHROPIC_API_KEY; each question is billed to that account.
    Ask {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        /// The question, in quotes.
        question: String,
        /// The Claude model to ask.
        #[arg(long, default_value = "claude-opus-5-5")]
        model: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// The coach: what the build's numbers mean and what to do, in order.
    Coach {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// The build compared with up to 10 reference builds of the same main
    /// skill and ascendancy, each difference measured in the build.
    Transplant {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        /// Reference builds, each a PoB code, a file or a build link.
        #[arg(required = true, num_args = 1..=10)]
        references: Vec<String>,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
        /// Trade league, for search links and gem prices.
        #[arg(long)]
        league: Option<String>,
        /// Skip the exchange prices (no network).
        #[arg(long)]
        offline: bool,
    },

    /// What to change on the character, in what order: real changes (gems,
    /// gear mods, passive tree) each measured by PoB.
    Fixes {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
        /// Trade league, for gear search links and gem prices.
        #[arg(long)]
        league: Option<String>,
        /// Also search the passive tree (about a minute more).
        #[arg(long)]
        tree: bool,
        /// Skip the exchange prices (no network).
        #[arg(long)]
        offline: bool,
    },

    /// Proves the numbers: redoes every what-if the diagnosis and the
    /// realistic numbers use by writing the change into the build file and
    /// loading it in fresh PoB engines, then compares each number exactly.
    Audit {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
        /// List every number compared, not only those that differ.
        #[arg(long)]
        all: bool,
    },

    /// What is wrong with the build, most important first, each fix
    /// measured by PoB.
    Diagnose {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// What to look for on gear: what each stat that can roll in a slot is
    /// worth to the build, and a trade search link ranked by it. Without
    /// --slot, lists the slots.
    Gear {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        /// The slot to measure, as listed ("Ring 1", "Body Armour", …).
        #[arg(long)]
        slot: Option<String>,
        /// Your league, for the trade link.
        #[arg(long)]
        league: Option<String>,
        /// What the trade search ranks by.
        #[arg(long, value_enum, default_value = "balanced")]
        goal: GearGoalArg,
        /// Highest price, in --currency.
        #[arg(long)]
        max_price: Option<f64>,
        #[arg(long, default_value = "exalted")]
        currency: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// Whether an item is an upgrade: PoB equips it in each slot it fits,
    /// exactly as given, and recalculates the build.
    Item {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        /// A file with the item's text (copy it in game with Ctrl+C), or
        /// `-` to read it from standard input.
        item: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// Show what each combat condition the build assumes is worth, and its
    /// numbers without them (or with only the ones you keep).
    Realistic {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        /// Keep conditions whose label contains this text (case-insensitive),
        /// for conditions you really sustain. Repeatable.
        #[arg(long)]
        keep: Vec<String>,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        /// PoB engines to run in parallel (about 300 MB each). Defaults to
        /// the number of CPU cores, at most 8.
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// A unique item's text from Path of Building's data (roll ranges as
    /// PoB stores them; PoB uses the middle of each range), ready for
    /// `mirrorbound-cli item`. A partial name lists the matches.
    Unique {
        /// The item's name, or part of it.
        name: String,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
    },

    /// What currency trades for now on the Currency Exchange, and what each
    /// did from this day of past leagues on (GGG's exchange history).
    Market {
        /// The league (default: the most active challenge league).
        #[arg(long)]
        league: Option<String>,
        /// Show the past leagues from this day on, without reading today's
        /// market (for planning before a league starts).
        #[arg(long)]
        day: Option<usize>,
    },

    /// Measure the past leagues again from GGG's exchange history (about
    /// a thousand requests; tens of minutes).
    MarketStudy {
        /// Where to write league_start.json (and names.json).
        #[arg(long)]
        out: PathBuf,
        /// Also read currency names from poe2db.tw.
        #[arg(long)]
        names: bool,
        /// Only read the names.
        #[arg(long)]
        names_only: bool,
    },

    /// The ranked to-do list: changes that improve the build most, each
    /// applied and recalculated exactly by PoB. Covers the passive tree.
    Todo {
        /// A PoB code, a path to a code or XML file, or a build link.
        build: String,
        /// What to improve.
        #[arg(long, value_enum, default_value = "damage")]
        goal: GoalArg,
        /// Combat conditions you really sustain (as in `mirrorbound-cli realistic`);
        /// all others are removed before scoring. Repeatable.
        #[arg(long)]
        keep: Vec<String>,
        /// Consider nodes up to this many points away.
        #[arg(long, default_value_t = 6)]
        max_distance: u32,
        /// How much of the side you are not optimising the plan may give up,
        /// in percent of its starting value: survival when the goal is
        /// damage, damage when it is survival. A number, or "any".
        #[arg(long, default_value = "0", value_parser = parse_max_loss)]
        max_loss: MaxLoss,
        /// At most this many steps.
        #[arg(long, default_value_t = 5)]
        steps: usize,
        /// Write the final tree as a PoB code to this file.
        #[arg(long)]
        export: Option<PathBuf>,
        #[arg(long, default_value = PINNED_POB)]
        pob: String,
        /// PoB engines to run in parallel (about 300 MB each).
        #[arg(long)]
        jobs: Option<usize>,
    },

    /// Run the fixture suite: every fixture build must reproduce its saved
    /// stats exactly on each PoB version it is recorded against.
    Verify {
        /// Fixture directory containing fixtures.toml.
        #[arg(long, default_value = "fixtures")]
        fixtures: PathBuf,
        /// Also run every fixture on every installed PoB version and print
        /// the match matrix (for recording new fixtures).
        #[arg(long)]
        sweep: bool,
    },
}

#[derive(Debug, Subcommand)]
enum EngineCommand {
    /// Download a PoB2 release from GitHub and verify every file.
    Install {
        #[arg(long, default_value = PINNED_POB)]
        version: String,
        /// Install from a release zip already on disk instead of downloading
        /// (the "Source code (zip)" of a PoB2 GitHub release).
        #[arg(long, conflicts_with = "version")]
        archive: Option<PathBuf>,
    },
    /// List installed PoB2 versions.
    List,
    /// Re-hash an installed version against PoB's manifest.
    Verify {
        #[arg(long, default_value = PINNED_POB)]
        version: String,
    },
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum GearGoalArg {
    /// Damage only.
    Damage,
    /// Total EHP and smallest max hit.
    Survival,
    /// Damage, Total EHP and smallest max hit.
    Balanced,
}

impl From<GearGoalArg> for analysis::gear::Goal {
    fn from(goal: GearGoalArg) -> Self {
        match goal {
            GearGoalArg::Damage => Self::Damage,
            GearGoalArg::Survival => Self::Survival,
            GearGoalArg::Balanced => Self::Balanced,
        }
    }
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum GoalArg {
    /// More damage; survival changes are shown alongside.
    Damage,
    /// A larger smallest max hit.
    Survival,
}

/// The installed PoB release `version`, with the command that installs it
/// when it is missing.
fn installed(data: &pob::DataDir, version: &str) -> AnyResult<pob::Install> {
    data.install(version).map_err(|err| match err {
        pob::Error::NotInstalled(v) => {
            format!("PoB2 {v} is not installed. Run: mirrorbound-cli engine install --version {v}")
                .into()
        }
        other => other.into(),
    })
}

fn print_json(value: &impl serde::Serialize) -> AnyResult<ExitCode> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(ExitCode::SUCCESS)
}

/// `--max-loss`: a percentage, or `None` for "any".
#[derive(Debug, Clone, Copy)]
struct MaxLoss(Option<f64>);

fn parse_max_loss(text: &str) -> Result<MaxLoss, String> {
    if text.eq_ignore_ascii_case("any") {
        return Ok(MaxLoss(None));
    }
    match text.trim_end_matches('%').parse::<f64>() {
        Ok(v) if v >= 0.0 => Ok(MaxLoss(Some(v))),
        _ => Err(format!(
            "expected a percentage like 5, or \"any\", not {text:?}"
        )),
    }
}

fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8)
}

fn main() -> ExitCode {
    // Exit quietly when output is piped into something that stops reading
    // (e.g. `| head`), as command-line tools do, instead of panicking.
    #[cfg(unix)]
    // SAFETY: restoring the default SIGPIPE disposition before any threads exist.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;

fn run(cli: Cli) -> AnyResult<ExitCode> {
    let data = pob::DataDir::new(cli.data_dir)?;
    if data.is_portable() {
        data.adopt_platform_installs();
    }
    match cli.command {
        Command::Unique { name, pob } => {
            let engine = pob::Engine::start(&installed(&data, &pob)?)?;
            let found = engine.find_unique(&name)?;
            if cli.json {
                return print_json(&found);
            }
            let items = found["items"].as_array().cloned().unwrap_or_default();
            if found["exact"] == true {
                println!("{}", items[0]["text"].as_str().unwrap_or(""));
                return Ok(ExitCode::SUCCESS);
            }
            if items.is_empty() {
                eprintln!("No unique in Path of Building's data matches \"{name}\".");
                return Ok(ExitCode::FAILURE);
            }
            eprintln!("No exact match for \"{name}\". Uniques containing it:");
            for item in &items {
                eprintln!("  {}", item["name"].as_str().unwrap_or(""));
            }
            return Ok(ExitCode::FAILURE);
        }
        Command::Market { league, day } => {
            return market::run(data.root(), league.as_deref(), day, cli.json);
        }
        Command::MarketStudy {
            out,
            names,
            names_only,
        } => return market::study(&out, names || names_only, !names_only),
        Command::Engine(EngineCommand::Install { version, archive }) => {
            let install = match archive {
                Some(zip) => pob::Install::from_archive(&zip, &data.pob_dir())?,
                None => {
                    let tag = format!("v{}", version.trim_start_matches('v'));
                    println!("Downloading PoB2 {tag} into {}", data.pob_dir().display());
                    let install = pob::Install::download(&tag, &data.pob_dir(), &|p| {
                        eprint!(
                            "\r  {} of {} files, {:.1} MB",
                            p.done,
                            p.total,
                            p.bytes as f64 / 1e6
                        );
                    });
                    eprintln!();
                    install?
                }
            };
            println!(
                "Installed and verified PoB2 {} at {}",
                install.version(),
                install.root().display()
            );
        }
        Command::Engine(EngineCommand::List) => {
            let installs = data.installs()?;
            if installs.is_empty() {
                println!("No PoB2 versions installed. Run: mirrorbound-cli engine install");
            }
            for install in installs {
                let pinned = if install.version().as_str() == PINNED_POB {
                    "  (pinned)"
                } else {
                    ""
                };
                println!(
                    "{}{pinned}  {}",
                    install.version(),
                    install.root().display()
                );
            }
        }
        Command::Engine(EngineCommand::Verify { version }) => {
            let install = installed(&data, &version)?;
            install.verify()?;
            println!("PoB2 {} matches its manifest.", install.version());
        }
        Command::Check { build, pob, all } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, 1)?;
            let xml = pob::input::read_build(&build)?;
            if cli.json {
                return print_json(&analysis::overview(&pool, &xml)?);
            }
            return check::run(&pool, &xml, all);
        }
        Command::Ask {
            build,
            question,
            model,
            pob,
            jobs,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            return ask::run(&pool, &xml, &question, &model, &data.root().join("market"));
        }
        Command::Coach { build, pob, jobs } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            let overview = analysis::overview(&pool, &xml)?;
            let diagnosis = analysis::diagnose(&pool, &xml)?;
            let realistic = analysis::realistic(&pool, &xml, &[])?;
            let brief = analysis::brief(&overview, &diagnosis, Some(&realistic));
            if cli.json {
                return print_json(&brief);
            }
            return coach::run(&brief);
        }
        Command::Fixes {
            build,
            pob,
            jobs,
            league,
            tree,
            offline,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            return fixes::run(&pool, &xml, data.root(), league, tree, offline, cli.json);
        }
        Command::Transplant {
            build,
            references,
            pob,
            jobs,
            league,
            offline,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            return transplant::run(
                &pool,
                &xml,
                &references,
                data.root(),
                league,
                offline,
                cli.json,
            );
        }
        Command::Audit {
            build,
            pob,
            jobs,
            all,
        } => {
            let install = installed(&data, &pob)?;
            let jobs = jobs.unwrap_or_else(default_jobs);
            let xml = pob::input::read_build(&build)?;
            let (diagnosis, realistic) = {
                let pool = pob::Pool::new(&install, jobs)?;
                (
                    analysis::diagnose(&pool, &xml)?,
                    analysis::realistic(&pool, &xml, &[])?,
                )
            };
            // The pool is gone: the audit's engines are new ones.
            let audit = analysis::audit(&install, jobs, &xml, &diagnosis, &realistic)?;
            if cli.json {
                let printed = print_json(&audit)?;
                return Ok(if audit.counts().1 == 0 {
                    printed
                } else {
                    ExitCode::FAILURE
                });
            }
            return audit::run(&audit, all);
        }
        Command::Diagnose { build, pob, jobs } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            if cli.json {
                return print_json(&analysis::diagnose(&pool, &xml)?);
            }
            return diagnose::run(&pool, &xml);
        }
        Command::Gear {
            build,
            slot,
            league,
            goal,
            max_price,
            currency,
            pob,
            jobs,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            let options = league.map(|league| analysis::TradeOptions {
                league,
                goal: goal.into(),
                max_price,
                currency: Some(currency),
                any_base: false,
            });
            return gear::run(&pool, &xml, slot.as_deref(), options.as_ref(), cli.json);
        }
        Command::Item {
            build,
            item,
            pob,
            jobs,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            let text = if item == "-" {
                std::io::read_to_string(std::io::stdin())?
            } else {
                std::fs::read_to_string(&item)?
            };
            if cli.json {
                return print_json(&analysis::item_check(&pool, &xml, &text)?);
            }
            return item::run(&pool, &xml, &text);
        }
        Command::Realistic {
            build,
            keep,
            pob,
            jobs,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            let kept = conditions::kept_vars(&pool, &xml, &keep)?;
            if cli.json {
                return print_json(&analysis::realistic(&pool, &xml, &kept)?);
            }
            return realistic::run(&pool, &xml, &kept);
        }
        Command::Todo {
            build,
            goal,
            keep,
            max_distance,
            max_loss,
            steps,
            export,
            pob,
            jobs,
        } => {
            let pool = pob::Pool::new(&installed(&data, &pob)?, jobs.unwrap_or_else(default_jobs))?;
            let xml = pob::input::read_build(&build)?;
            let options = analysis::PlanOptions {
                kept: conditions::kept_vars(&pool, &xml, &keep)?,
                goal: match goal {
                    GoalArg::Damage => analysis::Goal::Damage,
                    GoalArg::Survival => analysis::Goal::Survival,
                },
                max_distance,
                steps,
                max_other_loss: max_loss.0,
            };
            if cli.json {
                return print_json(&analysis::plan(&pool, &xml, &options, &|_| {}, &|| false)?);
            }
            return todo::run(&pool, &xml, &options, export);
        }
        Command::Verify { fixtures, sweep } => {
            return fixtures::verify(&data, &fixtures, sweep);
        }
    }
    Ok(ExitCode::SUCCESS)
}
