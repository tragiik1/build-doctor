//! Proof that Build Doctor's what-if numbers are PoB's.
//!
//! Every what-if (a resistance raised, one more skill level, a condition
//! switched off) is calculated in the pool by changing the loaded build in
//! place and putting it back. The audit does each one the slow, plain way
//! instead: it writes the change into the build file itself (the line in the
//! Custom Modifiers box, the config option removed), loads that file into
//! fresh PoB engines that never ran a what-if, and compares PoB's numbers
//! with the ones Build Doctor showed. They must be equal, not close.

use pob::{Engine, Install, StatKind, StatSheet, config_xml};
use serde::Serialize;

use crate::diagnose::{Diagnosis, Effect, damage_effect};
use crate::realistic::Realistic;
use crate::{BuildInfo, Result, pct};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Audit {
    pub build: BuildInfo,
    pub checks: Vec<Check>,
    /// What-ifs no build file can express (an option PoB turns on by
    /// default that no saved value turns off), so not redone.
    pub not_saveable: Vec<String>,
}

impl Audit {
    /// Numbers compared, and how many differ.
    pub fn counts(&self) -> (usize, usize) {
        let numbers = self.checks.iter().flat_map(|c| &c.numbers);
        (
            numbers.clone().count(),
            numbers.filter(|n| !n.matches()).count(),
        )
    }
}

/// One what-if, redone from a build file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// What was changed, in words.
    pub what: String,
    pub numbers: Vec<Number>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Number {
    pub label: String,
    /// What Build Doctor showed.
    pub shown: f64,
    /// What PoB calculates from the edited build file; none when PoB has no
    /// such number for it.
    pub fresh: Option<f64>,
    /// Exactly equal (JSON has no infinity, so this says it for the UI).
    pub matches: bool,
}

impl Number {
    fn new(label: String, shown: f64, fresh: Option<f64>) -> Self {
        Self {
            matches: fresh.is_some_and(|f| same(f, shown)),
            label,
            shown,
            fresh,
        }
    }

    pub fn matches(&self) -> bool {
        self.matches
    }
}

/// Equal, with infinities equal to each other (PoB's max hit can be
/// infinite) and nothing else forgiven.
fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// A build file to load, and what to compare once PoB has calculated it.
struct Job {
    what: String,
    xml: String,
    compare: Compare,
}

enum Compare {
    /// Effects of a fix: before against the original, after against this.
    Effects(Vec<Effect>),
    /// The realistic page's values per metric, and the original's.
    Metrics {
        labels: Vec<&'static str>,
        shown: Vec<f64>,
        keys: Vec<&'static str>,
    },
    /// A condition's percent change per metric.
    Changes {
        labels: Vec<&'static str>,
        shown: Vec<f64>,
        keys: Vec<&'static str>,
    },
}

/// Redoes every what-if in `diagnosis` and `realistic` (calculated with no
/// conditions kept) from edited build files, on `engines` fresh engines.
pub fn audit(
    install: &Install,
    engines: usize,
    xml: &str,
    diagnosis: &Diagnosis,
    realistic: &Realistic,
) -> Result<Audit> {
    let mut jobs = Vec::new();
    for finding in &diagnosis.findings {
        if finding.effects.is_empty() {
            continue;
        }
        let edited = if let Some(fix) = &finding.fix {
            config_xml::with_custom_mods(xml, &[fix])?
        } else if finding.title.starts_with("PoB uses the ") {
            config_xml::without_inputs(xml, &["resistancePenalty"])?
        } else {
            continue;
        };
        jobs.push(Job {
            what: match &finding.fix {
                Some(fix) => format!("{} — with {fix}", finding.title),
                None => format!("{} — without it", finding.title),
            },
            xml: edited,
            compare: Compare::Effects(finding.effects.clone()),
        });
    }
    for level in &diagnosis.levels {
        jobs.push(Job {
            what: format!("With {}", level.line),
            xml: config_xml::with_custom_mods(xml, &[&level.line])?,
            compare: Compare::Effects(vec![level.damage.clone()]),
        });
    }
    let labels: Vec<&'static str> = realistic.metrics.iter().map(|m| m.label).collect();
    let keys: Vec<&'static str> = realistic.metrics.iter().map(|m| m.key).collect();
    jobs.push(Job {
        what: "Realistic: configured numbers".into(),
        xml: xml.to_owned(),
        compare: Compare::Metrics {
            labels: labels.clone(),
            shown: realistic.configured.clone(),
            keys: keys.clone(),
        },
    });
    let all: Vec<_> = realistic
        .conditions
        .iter()
        .map(|c| off(&c.condition))
        .collect();
    let mut not_saveable = Vec::new();
    if !all.is_empty() {
        match config_xml::switched_off(xml, &all)? {
            Some(edited) => jobs.push(Job {
                what: "Realistic: every condition off".into(),
                xml: edited,
                compare: Compare::Metrics {
                    labels: labels.clone(),
                    shown: realistic.floor.clone(),
                    keys: keys.clone(),
                },
            }),
            None => not_saveable.push("Realistic: every condition off".to_owned()),
        }
    }
    for impact in &realistic.conditions {
        let what = format!("Realistic: without “{}”", impact.condition.label);
        match config_xml::switched_off(xml, &[off(&impact.condition)])? {
            Some(edited) => jobs.push(Job {
                what,
                xml: edited,
                compare: Compare::Changes {
                    labels: labels.clone(),
                    shown: impact.changes.clone(),
                    keys: keys.clone(),
                },
            }),
            None => not_saveable.push(what),
        }
    }

    // The unchanged build first: every "before" is compared with it.
    let files = std::iter::once(xml.to_owned())
        .chain(jobs.iter().map(|j| j.xml.clone()))
        .collect();
    let sheets = load_all(install, engines, files)?;
    let original = &sheets[0];
    let checks = jobs
        .into_iter()
        .zip(&sheets[1..])
        .map(|(job, sheet)| Check {
            what: job.what,
            numbers: compare(job.compare, original, sheet),
        })
        .collect();
    Ok(Audit {
        build: diagnosis.build.clone(),
        checks,
        not_saveable,
    })
}

fn off(c: &crate::AssumptionRow) -> (&str, &pob::SwitchOff) {
    (c.var.as_str(), &c.off)
}

fn compare(compare: Compare, original: &StatSheet, fresh: &StatSheet) -> Vec<Number> {
    match compare {
        Compare::Effects(effects) => effects
            .iter()
            .flat_map(|e| {
                [
                    Number::new(
                        format!("{} before", e.label),
                        e.before,
                        effect_value(&e.label, original, original),
                    ),
                    Number::new(
                        format!("{} after", e.label),
                        e.after,
                        effect_value(&e.label, original, fresh),
                    ),
                ]
            })
            .collect(),
        Compare::Metrics {
            labels,
            shown,
            keys,
        } => labels
            .iter()
            .zip(&shown)
            .zip(&keys)
            .map(|((label, shown), key)| {
                Number::new(
                    (*label).to_owned(),
                    *shown,
                    Some(metric(key, fresh).unwrap_or(0.0)),
                )
            })
            .collect(),
        Compare::Changes {
            labels,
            shown,
            keys,
        } => labels
            .iter()
            .zip(&shown)
            .zip(&keys)
            .map(|((label, shown), key)| {
                Number::new(
                    format!("{label} change %"),
                    *shown,
                    Some(pct(
                        metric(key, original).unwrap_or(0.0),
                        metric(key, fresh).unwrap_or(0.0),
                    )),
                )
            })
            .collect(),
    }
}

/// The value an effect's label names, read from `sheet` (`base` decides
/// which damage number the build uses, as the diagnosis does).
fn effect_value(label: &str, base: &StatSheet, sheet: &StatSheet) -> Option<f64> {
    match label {
        "Full DPS" | "DPS" => {
            let (named, _, after) = damage_effect(base, sheet);
            (named == label).then_some(after)
        }
        "Total EHP" => sheet.player("TotalEHP"),
        _ => {
            if let Some(kind) = label.strip_suffix(" max hit") {
                sheet.player(&format!("{kind}MaximumHitTaken"))
            } else if let Some(element) = label.strip_suffix(" resistance") {
                sheet.player(&format!("{element}Resist"))
            } else {
                None
            }
        }
    }
}

fn metric(key: &str, sheet: &StatSheet) -> Option<f64> {
    match key {
        "fullDps" => sheet.player("FullDPS"),
        "combinedDps" => sheet.player("CombinedDPS"),
        "minionDps" => sheet
            .get(StatKind::Minion, "CombinedDPS")
            .and_then(pob::Stat::number),
        "ehp" => sheet.player("TotalEHP"),
        _ => crate::realistic::smallest_max_hit(sheet).map(|(v, _)| v),
    }
}

/// Loads each build file into one of `engines` fresh engines (started here,
/// never used for a what-if) and returns PoB's stats for each, in order.
fn load_all(install: &Install, engines: usize, files: Vec<String>) -> Result<Vec<StatSheet>> {
    use std::sync::Mutex;
    let queue = Mutex::new(files.into_iter().enumerate().collect::<Vec<_>>());
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| -> Result<()> {
        let workers: Vec<_> = (0..engines.max(1))
            .map(|_| {
                scope.spawn(|| -> Result<()> {
                    let engine = Engine::start(install)?;
                    loop {
                        let next = queue.lock().expect("queue lock").pop();
                        let Some((index, xml)) = next else {
                            return Ok(());
                        };
                        let stats = engine.load(&xml)?.stats;
                        results.lock().expect("results lock").push((index, stats));
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().expect("an audit engine panicked")?;
        }
        Ok(())
    })?;
    let mut results = results.into_inner().expect("results lock");
    results.sort_by_key(|(i, _)| *i);
    Ok(results.into_iter().map(|(_, s)| s).collect())
}
