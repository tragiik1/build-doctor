//! GGG's public Currency Exchange history for Path of Exile 2: one digest per
//! hour of every trade made on the in-game exchange, per league and currency
//! pair (<https://www.pathofexile.com/developer/docs/reference>, "Currency
//! Exchange"). No account or key is needed. The current hour is never
//! available; each digest is fixed once published.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const DIVINE: &str = "Metadata/Items/Currency/CurrencyModValues";
pub const EXALTED: &str = "Metadata/Items/Currency/CurrencyAddModToRare";
pub const CHAOS: &str = "Metadata/Items/Currency/CurrencyRerollRare";
pub const MIRROR: &str = "Metadata/Items/Currency/CurrencyDuplicate";

const BASE: &str = "https://web.poecdn.com/api/currency-exchange/poe2/";
/// The first hour of the history (Path of Exile 2's early access launch).
pub const FIRST_HOUR: u64 = 1_733_515_200;
const HOUR: u64 = 3600;

/// One hour of trades.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Digest {
    #[serde(default)]
    pub markets: Vec<Market>,
}

/// What was traded in one league between two currencies in one hour.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Market {
    pub league: String,
    pub market_pair: [String; 2],
    /// How much of each currency changed hands.
    pub volume_traded: HashMap<String, u64>,
}

impl Digest {
    /// The markets of one league.
    pub fn league<'a>(&'a self, league: &'a str) -> impl Iterator<Item = &'a Market> + 'a {
        self.markets.iter().filter(move |m| m.league == league)
    }

    /// This digest with only `league`'s markets.
    pub fn only(&self, league: &str) -> Digest {
        Digest {
            markets: self.league(league).cloned().collect(),
        }
    }
}

/// Reads the exchange history.
#[derive(Debug, Clone)]
pub struct Exchange {
    agent: ureq::Agent,
    base: String,
}

impl Default for Exchange {
    fn default() -> Self {
        Self::new()
    }
}

impl Exchange {
    pub fn new() -> Self {
        Self::with_base(BASE)
    }

    /// Reads from another address (tests).
    pub fn with_base(base: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .user_agent(concat!(
                "build-doctor/",
                env!("CARGO_PKG_VERSION"),
                " (github.com/tragiik1/build-doctor)"
            ))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .into();
        Self {
            agent,
            base: base.to_owned(),
        }
    }

    /// The trades of the hour starting at `hour` (a unix time on the hour).
    pub fn hour(&self, hour: u64) -> Result<Digest> {
        let url = format!("{}{}", self.base, hour - hour % HOUR);
        let mut last = None;
        for attempt in 0..3u64 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(5 * attempt));
            }
            match self.agent.get(&url).call() {
                Ok(response) => {
                    let bytes = response
                        .into_body()
                        .with_config()
                        .limit(64 << 20)
                        .read_to_vec()
                        .map_err(|e| {
                            Error::Network(format!("the exchange history for {hour}: {e}"))
                        })?;
                    return serde_json::from_slice(&bytes)
                        .map_err(|e| Error::Data(format!("the exchange history for {hour}: {e}")));
                }
                Err(e) => last = Some(e),
            }
        }
        Err(Error::Network(format!(
            "could not read GGG's exchange history: {}",
            last.map_or_else(String::new, |e| e.to_string())
        )))
    }
}

/// The start of the last hour whose digest is published.
pub fn last_complete_hour() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    now / HOUR * HOUR - HOUR
}
