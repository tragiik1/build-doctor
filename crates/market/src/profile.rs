//! What prices did in the first 21 days of past leagues: for each
//! currency, its daily price in Divine Orbs in each past challenge league,
//! measured from GGG's exchange history by [`crate::study`] and shipped with
//! the app (`data/league_start.json`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Days of each league covered (day 1 is the first 24 hours).
pub const DAYS: usize = 21;
/// Rules are given from day 2 to this day only. Tested by leaving each past
/// league out and checking the week-ahead rules built from the others
/// against it ([`Profile::holdout`]): from days 2 to 12 they were right 67%
/// to 85% of the time, 9 to 23 points above the best naive guess, every
/// day; from day 14 the edge was noise.
pub const RULE_DAYS: usize = 12;
/// A pattern needs at least this many leagues with prices on both days.
pub const MIN_LEAGUES: usize = 4;
/// A rule needs this share of leagues to agree on the direction...
pub const MIN_AGREEMENT: f64 = 0.8;
/// ...and a median move at least this large.
pub const MIN_MOVE: f64 = 0.25;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Where the numbers come from and when they were measured.
    pub source: String,
    pub generated: String,
    pub leagues: Vec<PastLeague>,
    /// Per currency: one row per league (in `leagues` order), one daily
    /// price in Divines per day, `None` where too little traded.
    pub prices: BTreeMap<String, Vec<Vec<Option<f64>>>>,
    /// Per currency: Divines' worth traded in a league's first week (the
    /// median over leagues), for listing what players hold first.
    #[serde(default)]
    pub traded: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PastLeague {
    pub name: String,
    /// Unix time of the league's first traded hour.
    pub start: u64,
}

/// What a currency's price did between two days, league by league.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pattern {
    pub from_day: usize,
    pub to_day: usize,
    /// Median change in Divines (0.5 = +50%).
    pub median: f64,
    /// Leagues whose change has the median's direction.
    pub agree: usize,
    /// Leagues with prices on both days.
    pub leagues: usize,
    pub changes: Vec<LeagueChange>,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeagueChange {
    pub league: String,
    pub change: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// Fell in Divines in (nearly) every league, by a lot.
    Falls,
    /// Rose in Divines in (nearly) every league, by a lot.
    Rises,
    /// No reliable direction, or too few leagues.
    Unclear,
}

impl Profile {
    /// The profile shipped with the app.
    pub fn bundled() -> &'static Profile {
        static PROFILE: OnceLock<Profile> = OnceLock::new();
        PROFILE.get_or_init(|| {
            serde_json::from_str(include_str!("../data/league_start.json"))
                .expect("the bundled league-start profile is valid")
        })
    }

    /// The price of `id` on `day` (1-based) in each league that has one.
    pub fn on_day(&self, id: &str, day: usize) -> Vec<(String, f64)> {
        let Some(rows) = self.prices.get(id) else {
            return Vec::new();
        };
        self.leagues
            .iter()
            .zip(rows)
            .filter_map(|(league, row)| {
                let price = (*row.get(day.checked_sub(1)?)?)?;
                Some((league.name.clone(), price))
            })
            .collect()
    }

    /// What `id` did from `from_day` to `to_day` (1-based, clamped to the
    /// days covered).
    pub fn pattern(&self, id: &str, from_day: usize, to_day: usize) -> Option<Pattern> {
        let from = from_day.clamp(1, DAYS);
        let to = to_day.clamp(1, DAYS);
        if to <= from {
            return None;
        }
        let rows = self.prices.get(id)?;
        let changes: Vec<LeagueChange> = self
            .leagues
            .iter()
            .zip(rows)
            .filter_map(|(league, row)| {
                let (a, b) = (row.get(from - 1).copied()??, row.get(to - 1).copied()??);
                (a > 0.0).then(|| LeagueChange {
                    league: league.name.clone(),
                    change: b / a - 1.0,
                })
            })
            .collect();
        if changes.is_empty() {
            return None;
        }
        let values: Vec<f64> = changes.iter().map(|c| c.change).collect();
        let (median, agree, verdict) = rule(&values, MIN_LEAGUES);
        let leagues = changes.len();
        Some(Pattern {
            from_day: from,
            to_day: to,
            median,
            agree,
            leagues,
            changes,
            verdict,
        })
    }
}

/// The median change, how many changes share its direction, and the rule:
/// at least `min_leagues` changes, at least `MIN_AGREEMENT` of them agreeing
/// and a median move of at least `MIN_MOVE`.
fn rule(changes: &[f64], min_leagues: usize) -> (f64, usize, Verdict) {
    let median = median(changes.to_vec());
    let agree = changes
        .iter()
        .filter(|c| (**c > 0.0) == (median > 0.0) && **c != 0.0)
        .count();
    let reliable = changes.len() >= min_leagues
        && agree as f64 >= MIN_AGREEMENT * changes.len() as f64
        && median.abs() >= MIN_MOVE;
    let verdict = match (reliable, median > 0.0) {
        (false, _) => Verdict::Unclear,
        (true, true) => Verdict::Rises,
        (true, false) => Verdict::Falls,
    };
    (median, agree, verdict)
}

/// How rules from one day did against a league they were not built from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accuracy {
    pub day: usize,
    /// Rules tested, over every league left out in turn.
    pub rules: usize,
    /// Share whose direction the left-out league followed.
    pub right: f64,
    /// The best naive guess's share: every currency falls, or every one rises.
    pub naive: f64,
}

impl Profile {
    /// The `n` currencies traded most in a league's first week: the ones a
    /// player can buy and sell in bulk.
    pub fn most_traded(&self, n: usize) -> Vec<&str> {
        let mut ids: Vec<(&str, f64)> = self
            .traded
            .iter()
            .map(|(id, t)| (id.as_str(), *t))
            .collect();
        ids.sort_by(|a, b| b.1.total_cmp(&a.1));
        ids.into_iter().take(n).map(|(id, _)| id).collect()
    }

    /// Leave-one-league-out test of the `horizon`-day rules from each day:
    /// rules are built from the other leagues (one fewer league needed) and
    /// checked against the one left out.
    pub fn holdout(&self, horizon: usize) -> Vec<Accuracy> {
        self.holdout_for(horizon, |_| true)
    }

    /// [`Profile::holdout`] over the currencies `keep` accepts.
    pub fn holdout_for(&self, horizon: usize, keep: impl Fn(&str) -> bool) -> Vec<Accuracy> {
        let change = |row: &Vec<Option<f64>>, from: usize, to: usize| -> Option<f64> {
            let (a, b) = (row.get(from - 1).copied()??, row.get(to - 1).copied()??);
            (a > 0.0).then(|| b / a - 1.0)
        };
        let mut out = Vec::new();
        for day in 2..=DAYS.saturating_sub(horizon) {
            let (mut rules, mut right, mut falls, mut seen) = (0, 0, 0, 0);
            for (id, rows) in &self.prices {
                if !keep(id) {
                    continue;
                }
                for (held, held_row) in rows.iter().enumerate() {
                    let Some(actual) = change(held_row, day, day + horizon) else {
                        continue;
                    };
                    seen += 1;
                    falls += usize::from(actual < 0.0);
                    let others: Vec<f64> = rows
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != held)
                        .filter_map(|(_, row)| change(row, day, day + horizon))
                        .collect();
                    let (median, _, verdict) = rule(&others, MIN_LEAGUES - 1);
                    if verdict != Verdict::Unclear {
                        rules += 1;
                        right += usize::from((actual > 0.0) == (median > 0.0));
                    }
                }
            }
            if seen > 0 {
                out.push(Accuracy {
                    day,
                    rules,
                    right: right as f64 / rules.max(1) as f64,
                    naive: falls.max(seen - falls) as f64 / seen as f64,
                });
            }
        }
        out
    }
}

pub(crate) fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        let leagues = (1..=5)
            .map(|i| PastLeague {
                name: format!("L{i}"),
                start: 0,
            })
            .collect();
        let falls: Vec<Vec<Option<f64>>> = [1.0, 0.9, 1.2, 1.0, 0.8]
            .iter()
            .map(|&s| {
                (0..DAYS)
                    .map(|d| Some(s * (1.0 - 0.04 * d as f64)))
                    .collect()
            })
            .collect();
        let mixed: Vec<Vec<Option<f64>>> = (0..5)
            .map(|i| {
                (0..DAYS)
                    .map(|d| Some(1.0 + if i % 2 == 0 { 0.1 } else { -0.1 } * d as f64))
                    .collect()
            })
            .collect();
        let thin: Vec<Vec<Option<f64>>> = (0..5)
            .map(|i| {
                (0..DAYS)
                    .map(|d| (i < 2 || d < 3).then_some(1.0 + d as f64))
                    .collect()
            })
            .collect();
        Profile {
            source: "test".into(),
            generated: "today".into(),
            leagues,
            prices: [
                ("falls".into(), falls),
                ("mixed".into(), mixed),
                ("thin".into(), thin),
            ]
            .into(),
            traded: BTreeMap::new(),
        }
    }

    #[test]
    fn falls_when_every_league_falls_a_lot() {
        let p = profile().pattern("falls", 2, 9).unwrap();
        assert_eq!((p.from_day, p.to_day, p.leagues, p.agree), (2, 9, 5, 5));
        assert!((p.median - (0.68 / 0.96 - 1.0)).abs() < 1e-9);
        assert_eq!(p.verdict, Verdict::Falls);
    }

    #[test]
    fn no_rule_without_agreement_or_enough_leagues() {
        assert_eq!(
            profile().pattern("mixed", 2, 9).unwrap().verdict,
            Verdict::Unclear
        );
        let thin = profile().pattern("thin", 2, 9).unwrap();
        assert_eq!(thin.leagues, 2);
        assert_eq!(thin.verdict, Verdict::Unclear);
        assert!(profile().pattern("unknown", 2, 9).is_none());
        assert!(profile().pattern("falls", 9, 2).is_none());
    }

    #[test]
    fn holdout_checks_each_league_against_the_others() {
        let accuracy = profile().holdout(7);
        let day2 = accuracy.iter().find(|a| a.day == 2).unwrap();
        // "falls" falls in every league, so each left-out league follows the
        // rule built from the others; "mixed" and "thin" give no rule.
        assert_eq!(day2.rules, 5);
        assert_eq!(day2.right, 1.0);
        assert_eq!(accuracy.last().unwrap().day, DAYS - 7);
    }

    #[test]
    fn shipped_rules_beat_a_naive_guess_in_their_window() {
        let profile = Profile::bundled();
        let accuracy = profile.holdout(7);
        for a in accuracy.iter().filter(|a| a.day <= RULE_DAYS) {
            println!(
                "day {:2}: {:3} rules, right {:.0}%, naive {:.0}%",
                a.day,
                a.rules,
                a.right * 100.0,
                a.naive * 100.0
            );
            assert!(a.rules >= 50, "day {}: {} rules", a.day, a.rules);
            assert!(a.right > a.naive + 0.05, "day {}: {a:?}", a.day);
        }
    }

    #[test]
    fn days_are_clamped_and_read_per_league() {
        let p = profile().pattern("falls", 15, DAYS + 30).unwrap();
        assert_eq!(p.to_day, DAYS);
        let day1 = profile().on_day("falls", 1);
        assert_eq!(day1.len(), 5);
        assert_eq!(day1[0], ("L1".to_owned(), 1.0));
        assert!(profile().on_day("falls", 0).is_empty());
    }
}
