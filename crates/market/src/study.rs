//! Measures the league-start profile from GGG's exchange history: finds each
//! past challenge league's first traded hour, reads its first 21 days (see
//! [`sample_hours`]) and keeps each currency's volume-weighted daily price
//! in Divines. About 180 downloads per league; leagues are read side by
//! side.

use std::collections::BTreeMap;

use crate::exchange::{Digest, Exchange, FIRST_HOUR, last_complete_hour};
use crate::live::is_challenge;
use crate::prices::{Price, Volumes};
use crate::profile::{DAYS, PastLeague, Profile};
use crate::{Error, Result};

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
const WEEK: u64 = 7 * DAY;
/// A league counts once it traded this many currency pairs in a week's
/// sample hour (event and private leagues stay below).
const MIN_MARKETS: usize = 300;

/// Days whose trades measure how common a currency is.
const FIRST_WEEK: usize = 7;

/// One digest, after a pause: the study makes about a thousand requests.
fn fetch(exchange: &Exchange, hour: u64) -> Result<Digest> {
    std::thread::sleep(std::time::Duration::from_secs(1));
    exchange.hour(hour)
}

/// Hours after the start to read: every hour for three days, then every
/// four hours: prices move fastest early.
pub fn sample_hours() -> Vec<u64> {
    (0..72).chain((72..DAYS as u64 * 24).step_by(4)).collect()
}

/// Past challenge leagues with the whole measured span of history, with the
/// week before each first appeared and the week it did.
fn find_leagues(
    exchange: &Exchange,
    progress: &(dyn Fn(String) + Sync),
) -> Result<Vec<(String, u64, u64)>> {
    let last = last_complete_hour();
    let mut first_seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut hour = FIRST_HOUR + DAY;
    while hour + DAYS as u64 * DAY <= last {
        let digest = fetch(exchange, hour)?;
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for m in &digest.markets {
            *counts.entry(&m.league).or_default() += 1;
        }
        for (league, n) in counts {
            if n >= MIN_MARKETS && is_challenge(league) && !first_seen.contains_key(league) {
                progress(format!("Found {league}"));
                first_seen.insert(league.to_owned(), hour);
            }
        }
        hour += WEEK;
    }
    let mut leagues: Vec<(String, u64, u64)> = first_seen
        .into_iter()
        .map(|(name, seen)| (name, seen.saturating_sub(WEEK).max(FIRST_HOUR), seen))
        .collect();
    leagues.sort_by_key(|l| l.2);
    Ok(leagues)
}

/// The first hour `league` traded, at or before `present`: back a week at a
/// time from `absent` until it did not trade (a league can trade a little
/// before it counts as found), then halving.
fn first_hour(exchange: &Exchange, league: &str, absent: u64, present: u64) -> Result<u64> {
    let trades =
        |hour: u64| -> Result<bool> { Ok(fetch(exchange, hour)?.league(league).next().is_some()) };
    let mut absent = absent;
    let mut present = present;
    while trades(absent)? {
        if absent <= FIRST_HOUR {
            return Ok(FIRST_HOUR);
        }
        present = absent;
        absent = absent.saturating_sub(WEEK).max(FIRST_HOUR);
    }
    let (mut lo, mut hi) = (absent / HOUR, present / HOUR);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if trades(mid * HOUR)? {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Ok(hi * HOUR)
}

/// Daily prices in Divines for one league's measured days.
fn league_days(
    exchange: &Exchange,
    league: &str,
    start: u64,
) -> Result<Vec<BTreeMap<String, Price>>> {
    let mut days = vec![Volumes::default(); DAYS];
    for offset in sample_hours() {
        let digest = fetch(exchange, start + offset * HOUR)?;
        days[(offset / 24) as usize].add(&digest, league);
    }
    Ok(days
        .iter()
        .map(|v| v.prices().into_iter().collect())
        .collect())
}

/// One league's start and daily prices.
type Measured = (PastLeague, Vec<BTreeMap<String, Price>>);

/// Measures the profile. `progress` gets a line per step.
pub fn run(exchange: &Exchange, progress: &(dyn Fn(String) + Sync)) -> Result<Profile> {
    let found = find_leagues(exchange, progress)?;
    if found.is_empty() {
        return Err(Error::Data("no past challenge league found".into()));
    }
    let measured: Vec<Result<Measured>> = std::thread::scope(|scope| {
        let handles: Vec<_> = found
            .iter()
            .map(|(name, absent, present)| {
                let exchange = exchange.clone();
                scope.spawn(move || {
                    let start = first_hour(&exchange, name, *absent, *present)?;
                    progress(format!(
                        "{name}: first trades at {start}; reading {DAYS} days"
                    ));
                    let days = league_days(&exchange, name, start)?;
                    progress(format!("{name}: done"));
                    Ok((
                        PastLeague {
                            name: name.clone(),
                            start,
                        },
                        days,
                    ))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(Error::Data("a study thread failed".into())))
            })
            .collect()
    });
    let mut leagues = Vec::new();
    let mut per_league = Vec::new();
    for result in measured {
        let (league, days) = result?;
        leagues.push(league);
        per_league.push(days);
    }
    Ok(assemble(leagues, &per_league))
}

/// The profile from each league's daily prices: currencies priced on at
/// least three days in at least three leagues, to four significant digits.
pub fn assemble(leagues: Vec<PastLeague>, per_league: &[Vec<BTreeMap<String, Price>>]) -> Profile {
    let ids: std::collections::BTreeSet<&String> = per_league
        .iter()
        .flat_map(|days| days.iter().flat_map(|d| d.keys()))
        .collect();
    let mut prices = BTreeMap::new();
    let mut traded = BTreeMap::new();
    for id in ids {
        let rows: Vec<Vec<Option<f64>>> = per_league
            .iter()
            .map(|days| {
                days.iter()
                    .map(|d| d.get(id).map(|p| significant(p.divines)))
                    .collect()
            })
            .collect();
        let covered = rows
            .iter()
            .filter(|row| row.iter().flatten().count() >= 3)
            .count();
        if covered >= 3 {
            prices.insert(id.clone(), rows);
            let weeks: Vec<f64> = per_league
                .iter()
                .map(|days| {
                    days.iter()
                        .take(FIRST_WEEK)
                        .filter_map(|d| d.get(id))
                        .map(|p| p.traded)
                        .filter(|t| t.is_finite())
                        .sum()
                })
                .collect();
            traded.insert(id.clone(), significant(crate::profile::median(weeks)));
        }
    }
    Profile {
        source: "GGG's public Currency Exchange history for Path of Exile 2 \
                 (web.poecdn.com/api/currency-exchange/poe2): each past challenge league's \
                 first 21 days, daily volume-weighted prices in Divine Orbs."
            .into(),
        generated: crate::today(),
        leagues,
        prices,
        traded,
    }
}

fn significant(value: f64) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let digits = 4 - value.abs().log10().floor() as i32 - 1;
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_three_days_hourly_then_every_four_hours() {
        let hours = sample_hours();
        assert_eq!(hours[..3], [0, 1, 2]);
        assert!(hours.contains(&71) && hours.contains(&72) && hours.contains(&76));
        assert!(!hours.contains(&73));
        assert_eq!(*hours.last().unwrap(), DAYS as u64 * 24 - 4);
    }

    #[test]
    fn keeps_currencies_seen_in_three_leagues() {
        let price = |divines: f64| Price {
            divines,
            traded: 10.0,
        };
        let league = |with_rare: bool| -> Vec<BTreeMap<String, Price>> {
            (0..DAYS)
                .map(|d| {
                    let mut m =
                        BTreeMap::from([("common".to_owned(), price(0.123_456 + d as f64))]);
                    if with_rare {
                        m.insert("rare".into(), price(1.0));
                    }
                    m
                })
                .collect()
        };
        let names = |n: usize| -> Vec<PastLeague> {
            (0..n)
                .map(|i| PastLeague {
                    name: format!("L{i}"),
                    start: i as u64,
                })
                .collect()
        };
        let profile = assemble(names(3), &[league(true), league(false), league(false)]);
        assert!(profile.prices.contains_key("common"));
        assert!(!profile.prices.contains_key("rare"));
        assert_eq!(profile.prices["common"][0][0], Some(0.1235));
        assert_eq!(profile.prices["common"][2][20], Some(20.12));
        // Seven days of 10 Divines traded, in every league.
        assert_eq!(profile.traded["common"], 70.0);
        assert!(!profile.traded.contains_key("rare"));
    }

    #[test]
    fn rounds_to_four_significant_digits() {
        assert_eq!(significant(1234.567), 1235.0);
        assert_eq!(significant(0.000_123_456), 0.000_123_5);
        assert_eq!(significant(0.0), 0.0);
    }
}
