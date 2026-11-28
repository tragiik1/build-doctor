//! Prices in Divine Orbs from traded volumes: over a span of hours, the
//! Divines (or Exalted / Chaos, converted) paid for a currency divided by the
//! amount bought. Summing volumes first makes a single absurd trade (an
//! Exalted sold for a Divine) count only as much as its size.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::exchange::{CHAOS, DIVINE, Digest, EXALTED};

/// A price needs at least this many Divines' worth traded behind it.
pub const MIN_TRADED: f64 = 2.0;
/// Exalted or Chaos Orbs convert to Divines only when at least this many
/// Divines traded against them: a rate other prices rest on needs more.
pub const MIN_CONVERSION: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    /// Divine Orbs per one.
    pub divines: f64,
    /// Divines' worth traded behind the price.
    pub traded: f64,
}

/// Volumes summed over some hours, per currency pair (a, b): how much of a
/// and of b changed hands.
#[derive(Debug, Default, Clone)]
pub struct Volumes {
    pairs: HashMap<(String, String), (f64, f64)>,
}

impl Volumes {
    /// Adds `league`'s trades from one digest.
    pub fn add(&mut self, digest: &Digest, league: &str) {
        for market in digest.league(league) {
            let [a, b] = &market.market_pair;
            let va = market.volume_traded.get(a).copied().unwrap_or(0) as f64;
            let vb = market.volume_traded.get(b).copied().unwrap_or(0) as f64;
            if va > 0.0 && vb > 0.0 {
                let entry = self.pairs.entry((a.clone(), b.clone())).or_default();
                entry.0 += va;
                entry.1 += vb;
            }
        }
    }

    /// How many `quote` were paid per one `item`, and how many `item` traded.
    fn rate(&self, item: &str, quote: &str) -> Option<(f64, f64)> {
        let mut items = 0.0;
        let mut quotes = 0.0;
        if let Some((a, b)) = self.pairs.get(&(item.to_owned(), quote.to_owned())) {
            items += a;
            quotes += b;
        }
        if let Some((a, b)) = self.pairs.get(&(quote.to_owned(), item.to_owned())) {
            items += b;
            quotes += a;
        }
        (items > 0.0).then(|| (quotes / items, items))
    }

    /// Every currency's price in Divines with enough traded behind it: from
    /// its Divine market, else its Exalted market, else its Chaos market.
    pub fn prices(&self) -> BTreeMap<String, Price> {
        let mut out = BTreeMap::new();
        out.insert(
            DIVINE.to_owned(),
            Price {
                divines: 1.0,
                traded: f64::INFINITY,
            },
        );
        let in_divines = |quote: &str| -> Option<f64> {
            if quote == DIVINE {
                return Some(1.0);
            }
            let (per, items) = self.rate(DIVINE, quote)?;
            // `per` quote paid per Divine.
            (items >= MIN_CONVERSION).then(|| 1.0 / per)
        };
        let items: std::collections::BTreeSet<&String> =
            self.pairs.keys().flat_map(|(a, b)| [a, b]).collect();
        for item in items {
            if item == DIVINE {
                continue;
            }
            for quote in [DIVINE, EXALTED, CHAOS] {
                if item == quote {
                    continue;
                }
                let (Some((per, count)), Some(quote_value)) =
                    (self.rate(item, quote), in_divines(quote))
                else {
                    continue;
                };
                let divines = per * quote_value;
                let traded = count * divines;
                if traded >= MIN_TRADED {
                    out.insert(item.clone(), Price { divines, traded });
                    break;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::Market;

    fn market(a: &str, b: &str, va: u64, vb: u64) -> Market {
        Market {
            league: "L".into(),
            market_pair: [a.into(), b.into()],
            volume_traded: [(a.to_owned(), va), (b.to_owned(), vb)].into(),
        }
    }

    #[test]
    fn prices_from_volumes_in_either_order_and_through_exalted() {
        let digest = Digest {
            markets: vec![
                // 400 Exalted per Divine, in both pair orders.
                market(DIVINE, EXALTED, 100, 40_000),
                market(EXALTED, DIVINE, 40_000, 100),
                // A misclick: one Divine sold for one Exalted. Volume-weighted, it barely moves the price.
                market(DIVINE, EXALTED, 1, 1),
                // 20 Exalted per Regal, no Divine market.
                market("Regal", EXALTED, 1_000, 20_000),
                // Too little traded to price.
                market("Rare", DIVINE, 1, 1),
                market("Other", "Thing", 5, 5),
            ],
        };
        let mut volumes = Volumes::default();
        volumes.add(&digest, "L");
        volumes.add(&Digest::default(), "L");
        let prices = volumes.prices();
        let exalted = prices[EXALTED].divines;
        // 201 Divines for 80,001 Exalted in total.
        assert!((1.0 / exalted - 80_001.0 / 201.0).abs() < 1e-9, "{exalted}");
        let regal = prices["Regal"];
        assert!((regal.divines - 20.0 * exalted).abs() < 1e-9);
        assert!(regal.traded > 40.0);
        assert!(!prices.contains_key("Rare"));
        assert!(!prices.contains_key("Other"));
    }
}
