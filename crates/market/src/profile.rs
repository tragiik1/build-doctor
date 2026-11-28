//! What prices did in the first three weeks of past leagues: for each
//! currency, its daily price in Divine Orbs in each past challenge league,
//! measured from GGG's exchange history by [`crate::study`] and shipped with
//! the app (`data/league_start.json`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Days of each league covered (day 1 is the first 24 hours).
pub const DAYS: usize = 21;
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
        let median = median(changes.iter().map(|c| c.change).collect());
        let agree = changes
            .iter()
            .filter(|c| (c.change > 0.0) == (median > 0.0) && c.change != 0.0)
            .count();
        let leagues = changes.len();
        let reliable = leagues >= MIN_LEAGUES
            && agree as f64 >= MIN_AGREEMENT * leagues as f64
            && median.abs() >= MIN_MOVE;
        let verdict = match (reliable, median > 0.0) {
            (false, _) => Verdict::Unclear,
            (true, true) => Verdict::Rises,
            (true, false) => Verdict::Falls,
        };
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

fn median(mut values: Vec<f64>) -> f64 {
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
    fn days_are_clamped_and_read_per_league() {
        let p = profile().pattern("falls", 15, 40).unwrap();
        assert_eq!(p.to_day, DAYS);
        let day1 = profile().on_day("falls", 1);
        assert_eq!(day1.len(), 5);
        assert_eq!(day1[0], ("L1".to_owned(), 1.0));
        assert!(profile().on_day("falls", 0).is_empty());
    }
}
