//! Path of Exile 2's Currency Exchange: what currency trades for now, and
//! what it did in the first 21 days of past leagues, both from GGG's
//! public exchange history. Nothing here is an estimate: prices are
//! volume-weighted averages of real trades, and a timing rule is stated only
//! when past leagues agree.
//!
//! - [`exchange`]: the hourly history.
//! - [`prices`]: prices in Divine Orbs from traded volumes.
//! - [`profile`]: the past leagues' daily prices, shipped with the app, and
//!   what a currency did between two days of a league.
//! - [`live`]: the league now: which day it is and the last hours' prices.
//! - [`study`]: measures the profile again.
//! - [`names`]: currency names.

pub mod exchange;
pub mod live;
pub mod names;
pub mod prices;
pub mod profile;
pub mod study;

use serde::Serialize;

pub use exchange::Exchange;
pub use live::{Live, Snapshot};
pub use prices::Price;
pub use profile::{Pattern, Profile, Verdict};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Data(String),
    #[error("{0}")]
    NoLeague(String),
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Data(e.to_string())
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Days ahead a timing rule looks.
pub const HORIZON: usize = 7;

/// What a currency usually does from the league's current day on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timing {
    pub id: String,
    pub name: String,
    /// Divines per one now, when the league is running and it traded.
    pub now: Option<Price>,
    /// Divines' worth traded in a past league's first week (median).
    pub traded_first_week: f64,
    /// From today to `HORIZON` days later.
    pub week: Pattern,
    /// From today to the last day measured, when further.
    pub later: Option<Pattern>,
}

/// The day whose patterns apply: the league's day, or day 2 (the first full
/// day of trading) before a league starts or on its first day.
pub fn pattern_day(day: Option<usize>) -> usize {
    day.unwrap_or(2).clamp(2, profile::DAYS)
}

/// Every currency with a reliable rule from `day` on, falls first (largest
/// first), then rises (largest first). None after [`profile::RULE_DAYS`].
pub fn timings(profile: &Profile, day: usize, now: Option<&Snapshot>) -> Vec<Timing> {
    if day > profile::RULE_DAYS {
        return Vec::new();
    }
    let mut out: Vec<Timing> = profile
        .prices
        .keys()
        .filter_map(|id| {
            let week = profile.pattern(id, day, day + HORIZON)?;
            let later = profile
                .pattern(id, day, profile::DAYS)
                .filter(|p| p.to_day > week.to_day);
            let reliable = week.verdict != Verdict::Unclear
                || later
                    .as_ref()
                    .is_some_and(|p| p.verdict != Verdict::Unclear);
            reliable.then(|| Timing {
                id: id.clone(),
                name: names::name(id).0,
                now: now.and_then(|s| s.prices.get(id).copied()),
                traded_first_week: profile.traded.get(id).copied().unwrap_or(0.0),
                week,
                later,
            })
        })
        .collect();
    let key = |t: &Timing| {
        let p = if t.week.verdict != Verdict::Unclear {
            &t.week
        } else {
            t.later.as_ref().unwrap_or(&t.week)
        };
        (
            p.median > 0.0,
            if p.median > 0.0 { -p.median } else { p.median },
        )
    };
    out.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    out
}

/// Currencies counted as traded in bulk for the day's summary.
pub const LIQUID: usize = 50;
/// Moves listed per side in the summary.
pub const MOVES: usize = 6;

/// The day's summary: of the currencies traded in bulk, which to convert
/// away from and which to keep or buy, with how such rules did out of sample.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moves {
    pub day: usize,
    /// Usually lose value from here, most traded first.
    pub sell: Vec<Timing>,
    /// Usually gain value from here, most traded first.
    pub keep: Vec<Timing>,
    /// The leave-one-league-out test on these currencies, from this day.
    pub accuracy: Option<profile::Accuracy>,
}

/// The day's summary, when there are rules for the day.
pub fn moves(profile: &Profile, day: usize, timings: &[Timing]) -> Option<Moves> {
    if day > profile::RULE_DAYS {
        return None;
    }
    let liquid: std::collections::HashSet<&str> = profile.most_traded(LIQUID).into_iter().collect();
    let rule = |t: &Timing| -> Verdict {
        if t.week.verdict != Verdict::Unclear {
            t.week.verdict
        } else {
            t.later.as_ref().map_or(Verdict::Unclear, |p| p.verdict)
        }
    };
    let pick = |verdict: Verdict| -> Vec<Timing> {
        let mut list: Vec<Timing> = timings
            .iter()
            .filter(|t| liquid.contains(t.id.as_str()) && rule(t) == verdict)
            .cloned()
            .collect();
        list.sort_by(|a, b| b.traded_first_week.total_cmp(&a.traded_first_week));
        list.truncate(MOVES);
        list
    };
    Some(Moves {
        day,
        sell: pick(Verdict::Falls),
        keep: pick(Verdict::Rises),
        accuracy: profile
            .holdout_for(HORIZON, |id| liquid.contains(id))
            .into_iter()
            .find(|a| a.day == day),
    })
}

/// A number now against past leagues on the same day.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gauge {
    pub label: &'static str,
    pub now: Option<f64>,
    /// The day of past leagues compared.
    pub day: usize,
    pub past: Vec<(String, f64)>,
}

/// A currency's price now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceRow {
    pub id: String,
    pub name: String,
    pub divines: f64,
    /// Divines' worth traded behind the price.
    pub traded: f64,
}

/// Everything the market page shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The market now, when read.
    pub snapshot: Option<Snapshot>,
    /// The day the timing rules start from.
    pub pattern_day: usize,
    pub gauges: Vec<Gauge>,
    pub timings: Vec<Timing>,
    /// The day's summary for currencies traded in bulk.
    pub moves: Option<Moves>,
    /// Every currency traded now, most traded first.
    pub prices: Vec<PriceRow>,
    /// Exalted Orbs per Divine now, for showing small prices.
    pub exalted_per_divine: Option<f64>,
    pub history: Vec<String>,
    /// Days of past leagues measured.
    pub history_days: usize,
    /// The last day rules are given from.
    pub rule_days: usize,
    /// How the rules from `pattern_day` did against past leagues they were
    /// not built from, when there are rules.
    pub accuracy: Option<profile::Accuracy>,
    pub generated: String,
}

/// The market page for `snapshot`, or for `day` of a league without one.
pub fn view(profile: &Profile, snapshot: Option<Snapshot>, day: Option<usize>) -> View {
    let pattern_day = pattern_day(day.or(snapshot.as_ref().map(|s| s.day)));
    let gauge_day = snapshot
        .as_ref()
        .map_or(pattern_day, |s| s.day.clamp(1, profile::DAYS));
    let now = |id: &str| {
        snapshot
            .as_ref()
            .and_then(|s| s.prices.get(id))
            .map(|p| p.divines)
    };
    let gauges = vec![
        Gauge {
            label: "Exalted Orbs per Divine Orb",
            now: now(exchange::EXALTED).map(|v| 1.0 / v),
            day: gauge_day,
            past: profile
                .on_day(exchange::EXALTED, gauge_day)
                .into_iter()
                .map(|(l, v)| (l, 1.0 / v))
                .collect(),
        },
        Gauge {
            label: "Divine Orbs per Mirror of Kalandra",
            now: now(exchange::MIRROR),
            day: gauge_day,
            past: profile.on_day(exchange::MIRROR, gauge_day),
        },
    ];
    let mut prices: Vec<PriceRow> = snapshot
        .iter()
        .flat_map(|s| &s.prices)
        .filter(|(id, _)| id.as_str() != exchange::DIVINE)
        .map(|(id, p)| PriceRow {
            id: id.clone(),
            name: names::name(id).0,
            divines: p.divines,
            traded: p.traded,
        })
        .collect();
    prices.sort_by(|a, b| b.traded.total_cmp(&a.traded));
    let timings = timings(profile, pattern_day, snapshot.as_ref());
    View {
        moves: moves(profile, pattern_day, &timings),
        timings,
        prices,
        exalted_per_divine: now(exchange::EXALTED).map(|v| 1.0 / v),
        snapshot,
        pattern_day,
        gauges,
        history: profile.leagues.iter().map(|l| l.name.clone()).collect(),
        history_days: profile::DAYS,
        rule_days: profile::RULE_DAYS,
        accuracy: (pattern_day <= profile::RULE_DAYS)
            .then(|| {
                profile
                    .holdout(HORIZON)
                    .into_iter()
                    .find(|a| a.day == pattern_day)
            })
            .flatten(),
        generated: profile.generated.clone(),
    }
}

/// Today's date (UTC) as YYYY-MM-DD.
pub fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    let (y, m, d) = civil_from_days(i64::try_from(days).unwrap_or(0));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_day_starts_at_the_first_full_day() {
        assert_eq!(pattern_day(None), 2);
        assert_eq!(pattern_day(Some(1)), 2);
        assert_eq!(pattern_day(Some(9)), 9);
        assert_eq!(pattern_day(Some(60)), profile::DAYS);
    }

    #[test]
    fn the_days_summary_is_tested_and_short() {
        let profile = Profile::bundled();
        let timings = timings(profile, 2, None);
        let summary = moves(profile, 2, &timings).unwrap();
        assert!(!summary.sell.is_empty() && summary.sell.len() <= MOVES);
        assert!(!summary.keep.is_empty() && summary.keep.len() <= MOVES);
        let a = summary.accuracy.unwrap();
        // Measured 89% against 61% for the best naive guess.
        assert!(a.right > a.naive + 0.15, "{a:?}");
        assert!(moves(profile, profile::RULE_DAYS + 1, &[]).is_none());
    }

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_777), (2026, 11, 20));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn today_is_a_date() {
        let t = today();
        assert_eq!(t.len(), 10);
        assert!(t.starts_with("20"));
    }
}
