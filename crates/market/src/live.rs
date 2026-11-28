//! The market now: which league, which day of it, and what each currency
//! traded for in the last hours, from GGG's exchange history. Digests are
//! cached on disk (filtered to the league), so a league's start is searched
//! once and each hour is downloaded once.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::Serialize;

use crate::exchange::{Digest, Exchange, FIRST_HOUR, last_complete_hour};
use crate::prices::{Price, Volumes};
use crate::{Error, Result};

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// Hours of trades behind the current prices.
pub const RECENT_HOURS: u64 = 6;

/// Whether `name` is a softcore challenge league (not Standard, Hardcore or
/// a private league).
pub fn is_challenge(name: &str) -> bool {
    !(name == "Standard"
        || name == "Hardcore"
        || name.starts_with("HC ")
        || name.starts_with("Hardcore ")
        || name.contains("(PL"))
}

/// A league trading on the exchange now, with how many currency pairs it
/// traded in the last hour.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveLeague {
    pub name: String,
    pub markets: usize,
    pub challenge: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub league: String,
    /// Unix time of the league's first traded hour.
    pub start: u64,
    /// Day of the league (1 = its first 24 hours) at the last published hour.
    pub day: usize,
    /// The hours behind `prices`: from (inclusive) and to (exclusive).
    pub from: u64,
    pub to: u64,
    pub prices: BTreeMap<String, Price>,
}

/// Reads the market now, with a cache directory.
#[derive(Debug, Clone)]
pub struct Live {
    exchange: Exchange,
    cache: Option<PathBuf>,
}

impl Live {
    pub fn new(exchange: Exchange, cache: Option<PathBuf>) -> Self {
        Self { exchange, cache }
    }

    /// Leagues that traded in the last published hour, most active first.
    pub fn leagues(&self) -> Result<Vec<ActiveLeague>> {
        let digest = self.exchange.hour(last_complete_hour())?;
        Ok(active_leagues(&digest))
    }

    /// The market in `league`, or in the most active challenge league.
    pub fn snapshot(&self, league: Option<&str>) -> Result<Snapshot> {
        let last = last_complete_hour();
        let latest = self.exchange.hour(last)?;
        let league = match league {
            Some(name) => name.to_owned(),
            None => active_leagues(&latest)
                .into_iter()
                .find(|l| l.challenge)
                .map(|l| l.name)
                .ok_or_else(|| Error::NoLeague("no challenge league is trading".into()))?,
        };
        if latest.league(&league).next().is_none() {
            return Err(Error::NoLeague(format!(
                "{league} has no trades in the last hour"
            )));
        }
        self.store(&league, last, &latest.only(&league));
        let start = self.start(&league, last)?;
        let mut volumes = Volumes::default();
        let from = last + HOUR - RECENT_HOURS * HOUR;
        for hour in (from..=last).step_by(HOUR as usize) {
            volumes.add(&self.hour(&league, hour)?, &league);
        }
        Ok(Snapshot {
            day: ((last - start) / DAY) as usize + 1,
            league,
            start,
            from,
            to: last + HOUR,
            prices: volumes.prices(),
        })
    }

    /// The first hour `league` traded: going back a week at a time until it
    /// did not, then halving. Cached.
    fn start(&self, league: &str, last: u64) -> Result<u64> {
        let mut starts: BTreeMap<String, u64> = self
            .read("league-starts.json")
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if let Some(start) = starts.get(league) {
            return Ok(*start);
        }
        let trades = |hour: u64| -> Result<bool> {
            Ok(self.hour(league, hour)?.league(league).next().is_some())
        };
        let (mut absent, mut present) = (last, last);
        loop {
            let earlier = absent.saturating_sub(7 * DAY).max(FIRST_HOUR);
            if earlier == absent {
                break;
            }
            if trades(earlier)? {
                present = earlier;
                absent = earlier;
            } else {
                absent = earlier;
                break;
            }
        }
        if absent == present {
            // Traded since the history began.
            starts.insert(league.to_owned(), FIRST_HOUR);
            self.write("league-starts.json", &serde_json::to_string(&starts)?);
            return Ok(FIRST_HOUR);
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
        let start = hi * HOUR;
        starts.insert(league.to_owned(), start);
        self.write("league-starts.json", &serde_json::to_string(&starts)?);
        Ok(start)
    }

    /// One hour of `league`'s trades, from the cache or downloaded.
    fn hour(&self, league: &str, hour: u64) -> Result<Digest> {
        let name = format!("hours/{}-{hour}.json", slug(league));
        if let Some(digest) = self.read(&name).and_then(|t| serde_json::from_str(&t).ok()) {
            return Ok(digest);
        }
        let digest = self.exchange.hour(hour)?.only(league);
        self.store(league, hour, &digest);
        Ok(digest)
    }

    fn store(&self, league: &str, hour: u64, digest: &Digest) {
        if let Ok(text) = serde_json::to_string(digest) {
            self.write(&format!("hours/{}-{hour}.json", slug(league)), &text);
        }
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.cache.as_ref()?.join(name)).ok()
    }

    /// Best effort: without a cache, everything is downloaded again.
    fn write(&self, name: &str, text: &str) {
        if let Some(dir) = &self.cache {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, text);
        }
    }
}

fn active_leagues(digest: &Digest) -> Vec<ActiveLeague> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for market in &digest.markets {
        *counts.entry(&market.league).or_default() += 1;
    }
    let mut out: Vec<ActiveLeague> = counts
        .into_iter()
        .map(|(name, markets)| ActiveLeague {
            name: name.to_owned(),
            markets,
            challenge: is_challenge(name),
        })
        .collect();
    out.sort_by_key(|l| std::cmp::Reverse(l.markets));
    out
}

fn slug(league: &str) -> String {
    league
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_challenge_leagues() {
        for name in ["Forbidden Rites", "Conquerors of Wraeclast"] {
            assert!(is_challenge(name), "{name}");
        }
        for name in [
            "Standard",
            "Hardcore",
            "HC Forbidden Rites",
            "Full Release Stallathon (PL88398)",
        ] {
            assert!(!is_challenge(name), "{name}");
        }
    }

    #[test]
    fn file_names_are_plain() {
        assert_eq!(slug("HC Rise of the Abyssal"), "HC_Rise_of_the_Abyssal");
    }
}
