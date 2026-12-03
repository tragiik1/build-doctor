//! The profit journal: what the player tried and whether it made them
//! money. A session is one stretch of play on one strategy: the player
//! types what they own in divines when it starts and when it ends, and the
//! difference over the time played is what that strategy earned. Crafts,
//! flips and purchases are logged as decisions: what was spent and what came
//! back. Over time this ranks everything they tried by what it earns.
//!
//! The areas played come from the game's own log file (`Client.txt`), which
//! the game writes on disk: the journal reads the lines added since the
//! session started. Nothing is read from the game's memory and nothing is
//! sent to the game.
//!
//! Kept in `journal.json` under the data folder.

use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Play needed on a strategy before the journal judges it.
const MIN_SECONDS: u64 = 3600;
/// A gap between two area changes longer than this is not counted as time
/// in the area (the game was left open, the player was away).
const MAX_AREA_SECONDS: i64 = 2 * 3600;
/// Most bytes of the game log read in one go.
const MAX_READ: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Data {
    sessions: Vec<Session>,
    decisions: Vec<Decision>,
    /// The game log the player chose, when the usual places do not have it.
    log_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Session {
    id: u64,
    strategy: String,
    build: Option<String>,
    /// Unix seconds.
    started: u64,
    ended: Option<u64>,
    paused_seconds: u64,
    paused_at: Option<u64>,
    /// What the player owned, in divines.
    wealth_start: f64,
    wealth_end: Option<f64>,
    areas: Vec<Area>,
    /// Bytes of the game log read so far.
    log_offset: Option<u64>,
    /// The player's local time minus UTC, in minutes: the game log's times
    /// are local.
    tz_offset_minutes: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Area {
    name: String,
    /// The log's local time, as seconds since 1970 read as if it were UTC.
    entered: i64,
    /// Until the next area; none for the area the player is in.
    seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: u64,
    pub at: u64,
    /// "craft", "flip", "buy" or "other".
    pub kind: String,
    pub what: String,
    /// In divines.
    pub spent: f64,
    pub got: f64,
}

pub struct Journal {
    path: PathBuf,
    data: Mutex<Data>,
}

// ------------------------------------------------------------------ report

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub active: Option<Active>,
    /// Every strategy played, best earner first.
    pub strategies: Vec<Earner>,
    /// The same by build, when more than one build was played.
    pub builds: Vec<Earner>,
    pub overall: Option<Earner>,
    pub sessions: Vec<SessionRow>,
    pub decisions: Vec<Decision>,
    pub decision_kinds: Vec<KindTotal>,
    /// What the player owned at the end of the last session, in divines.
    pub latest_wealth: Option<f64>,
    pub log: LogStatus,
    /// Strategy names used before, most recent first.
    pub known_strategies: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Active {
    pub strategy: String,
    pub build: Option<String>,
    pub started: u64,
    /// Played so far, pauses left out.
    pub seconds: u64,
    pub paused: bool,
    pub wealth_start: f64,
    pub areas: Vec<AreaTime>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaTime {
    pub name: String,
    pub seconds: i64,
    pub visits: usize,
    pub hideout: bool,
}

/// What a strategy (or build) earned over every session played on it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Earner {
    pub name: String,
    pub sessions: usize,
    pub seconds: u64,
    pub gained: f64,
    pub per_hour: f64,
    /// "best", "above", "below", "losing" or "unsure" (too little play).
    pub verdict: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    pub id: u64,
    pub strategy: String,
    pub build: Option<String>,
    pub started: u64,
    pub seconds: u64,
    pub gained: f64,
    pub per_hour: f64,
    /// Where the time went, most first, hideouts left out.
    pub areas: Vec<AreaTime>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindTotal {
    pub kind: String,
    pub count: usize,
    pub spent: f64,
    pub got: f64,
    pub net: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogStatus {
    /// The game log being read, when found.
    pub path: Option<String>,
    /// The player chose it (rather than it being found).
    pub chosen: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Session {
    /// Seconds played, pauses left out, up to `at` (or its end).
    fn played(&self, at: u64) -> u64 {
        let end = self.ended.unwrap_or(at);
        let paused = self.paused_seconds + self.paused_at.map_or(0, |p| end.saturating_sub(p));
        end.saturating_sub(self.started).saturating_sub(paused)
    }

    fn gained(&self) -> Option<f64> {
        self.wealth_end.map(|end| end - self.wealth_start)
    }

    /// Time per area, most first. The area the player is in counts up to
    /// `local_now` (the log's clock).
    fn area_times(&self, local_now: Option<i64>) -> Vec<AreaTime> {
        let mut out: Vec<AreaTime> = Vec::new();
        for a in &self.areas {
            let seconds = a
                .seconds
                .or_else(|| local_now.map(|n| n - a.entered))
                .filter(|s| (0..=MAX_AREA_SECONDS).contains(s))
                .unwrap_or(0);
            match out.iter_mut().find(|t| t.name == a.name) {
                Some(t) => {
                    t.seconds += seconds;
                    t.visits += 1;
                }
                None => out.push(AreaTime {
                    hideout: is_hideout(&a.name),
                    name: a.name.clone(),
                    seconds,
                    visits: 1,
                }),
            }
        }
        out.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
        out
    }
}

fn is_hideout(area: &str) -> bool {
    area.contains("Hideout")
}

impl Journal {
    pub fn new(data_root: &Path) -> Self {
        let path = data_root.join("journal.json");
        let data = fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            path,
            data: Mutex::new(data),
        }
    }

    fn save(&self, data: &Data) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("Cannot save the journal: {e}"))?;
        }
        let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
        // Written whole, then moved into place, so a crash never leaves half
        // a journal.
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|e| format!("Cannot save the journal: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("Cannot save the journal: {e}"))
    }

    fn change<T>(&self, f: impl FnOnce(&mut Data) -> Result<T, String>) -> Result<T, String> {
        let mut data = self.data.lock().map_err(|e| e.to_string())?;
        let mut copy = data.clone();
        let out = f(&mut copy)?;
        self.save(&copy)?;
        *data = copy;
        Ok(out)
    }

    pub fn start(
        &self,
        strategy: &str,
        build: Option<String>,
        wealth: f64,
        tz_offset_minutes: i32,
    ) -> Result<(), String> {
        let strategy = strategy.trim();
        if strategy.is_empty() {
            return Err("Name what you are doing this session.".into());
        }
        check_wealth(wealth)?;
        self.change(|d| {
            if d.sessions.iter().any(|s| s.ended.is_none()) {
                return Err("A session is already running. End it first.".into());
            }
            let log_offset = log_file(d.log_path.as_deref())
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.len());
            let started = now();
            // Unique even for two sessions started in the same second.
            let id = d
                .sessions
                .iter()
                .map(|s| s.id)
                .max()
                .map_or(started, |m| (m + 1).max(started));
            d.sessions.push(Session {
                id,
                strategy: strategy.to_owned(),
                build,
                started,
                wealth_start: wealth,
                log_offset,
                tz_offset_minutes,
                ..Session::default()
            });
            Ok(())
        })
    }

    pub fn pause(&self, pause: bool) -> Result<(), String> {
        self.change(|d| {
            let s = active(d)?;
            let at = now();
            match (pause, s.paused_at) {
                (true, None) => s.paused_at = Some(at),
                (false, Some(p)) => {
                    s.paused_seconds += at.saturating_sub(p);
                    s.paused_at = None;
                }
                _ => {}
            }
            Ok(())
        })
    }

    pub fn end(&self, wealth: f64) -> Result<(), String> {
        check_wealth(wealth)?;
        self.poll();
        self.change(|d| {
            let s = active(d)?;
            let at = now();
            if let Some(p) = s.paused_at.take() {
                s.paused_seconds += at.saturating_sub(p);
            }
            // The area the player was in counts up to now.
            let local_now = at as i64 + i64::from(s.tz_offset_minutes) * 60;
            if let Some(last) = s.areas.last_mut() {
                last.seconds.get_or_insert(local_now - last.entered);
            }
            s.ended = Some(at);
            s.wealth_end = Some(wealth);
            Ok(())
        })
    }

    /// Drops the running session without keeping it.
    pub fn discard(&self) -> Result<(), String> {
        self.change(|d| {
            d.sessions.retain(|s| s.ended.is_some());
            Ok(())
        })
    }

    pub fn forget_session(&self, id: u64) -> Result<(), String> {
        self.change(|d| {
            d.sessions.retain(|s| s.id != id || s.ended.is_none());
            Ok(())
        })
    }

    pub fn decide(&self, kind: &str, what: &str, spent: f64, got: f64) -> Result<(), String> {
        if !["craft", "flip", "buy", "other"].contains(&kind) {
            return Err(format!("Unknown kind of decision: {kind}"));
        }
        check_wealth(spent)?;
        check_wealth(got)?;
        let what = what.trim();
        if what.is_empty() {
            return Err("Say what it was.".into());
        }
        self.change(|d| {
            let at = now();
            let id = d
                .decisions
                .iter()
                .map(|x| x.id)
                .max()
                .map_or(at, |m| (m + 1).max(at));
            d.decisions.push(Decision {
                id,
                at,
                kind: kind.to_owned(),
                what: what.to_owned(),
                spent,
                got,
            });
            Ok(())
        })
    }

    pub fn forget_decision(&self, id: u64) -> Result<(), String> {
        self.change(|d| {
            d.decisions.retain(|x| x.id != id);
            Ok(())
        })
    }

    /// Uses the game log at `path` (none: look in the usual places again).
    pub fn set_log(&self, path: Option<String>) -> Result<(), String> {
        let path = path
            .map(|p| p.trim().trim_matches('"').to_owned())
            .filter(|p| !p.is_empty());
        if let Some(p) = path.as_deref().filter(|p| !Path::new(p).is_file()) {
            return Err(format!("There is no file at {p}."));
        }
        self.change(|d| {
            d.log_path = path;
            // A running session reads the new file from its end.
            let len = log_file(d.log_path.as_deref())
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.len());
            if let Ok(s) = active(d) {
                s.log_offset = len;
            }
            Ok(())
        })
    }

    /// Reads what the game logged since the last read into the running
    /// session. Cheap when there is nothing new.
    pub fn poll(&self) {
        let Ok(mut data) = self.data.lock() else {
            return;
        };
        let Some(path) = log_file(data.log_path.as_deref()) else {
            return;
        };
        let Some(session) = data.sessions.iter_mut().find(|s| s.ended.is_none()) else {
            return;
        };
        let Ok(mut file) = fs::File::open(&path) else {
            return;
        };
        let len = file.metadata().map_or(0, |m| m.len());
        let Some(mut offset) = session.log_offset else {
            // The log was not there when the session started: it is read
            // from here on, and this place is kept so nothing after it is
            // missed.
            session.log_offset = Some(len);
            let _ = self.save(&data);
            return;
        };
        if len < offset {
            // The log was cleared: everything in it is new.
            offset = 0;
        }
        if len == offset {
            return;
        }
        let mut bytes = Vec::new();
        if file.seek(SeekFrom::Start(offset)).is_err()
            || file.take(MAX_READ).read_to_end(&mut bytes).is_err()
        {
            return;
        }
        // Only whole lines: the rest is read next time.
        let Some(last_newline) = bytes.iter().rposition(|b| *b == b'\n') else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes[..=last_newline]);
        for line in text.lines() {
            if let Some((entered, name)) = area_change(line) {
                add_area(&mut session.areas, entered, name);
            }
        }
        session.log_offset = Some(offset + last_newline as u64 + 1);
        // Saved under the lock: a change made meanwhile (a session ended)
        // must never be overwritten by this older copy.
        let _ = self.save(&data);
    }

    /// The game log in use: the player's choice, or the one found.
    pub fn log(&self) -> Option<PathBuf> {
        let chosen = self.data.lock().ok()?.log_path.clone();
        log_file(chosen.as_deref())
    }

    pub fn report(&self) -> Result<Report, String> {
        let data = self.data.lock().map_err(|e| e.to_string())?.clone();
        let at = now();
        let done: Vec<&Session> = data
            .sessions
            .iter()
            .filter(|s| s.ended.is_some() && s.wealth_end.is_some())
            .collect();
        let active = data.sessions.iter().find(|s| s.ended.is_none()).map(|s| {
            let local_now = at as i64 + i64::from(s.tz_offset_minutes) * 60;
            Active {
                strategy: s.strategy.clone(),
                build: s.build.clone(),
                started: s.started,
                seconds: s.played(at),
                paused: s.paused_at.is_some(),
                wealth_start: s.wealth_start,
                areas: s.area_times(Some(local_now)),
            }
        });
        let overall = earner("All sessions", &done, None);
        let mut strategies = group(&done, |s| s.strategy.clone(), overall.as_ref());
        let mut builds = group(
            &done,
            |s| s.build.clone().unwrap_or_else(|| "No build open".into()),
            overall.as_ref(),
        );
        if builds.len() < 2 {
            builds.clear();
        }
        best_first(&mut strategies);
        best_first(&mut builds);

        let mut sessions: Vec<SessionRow> = done
            .iter()
            .map(|s| {
                let seconds = s.played(at);
                let gained = s.gained().unwrap_or(0.0);
                SessionRow {
                    id: s.id,
                    strategy: s.strategy.clone(),
                    build: s.build.clone(),
                    started: s.started,
                    seconds,
                    gained,
                    per_hour: per_hour(gained, seconds),
                    areas: s
                        .area_times(None)
                        .into_iter()
                        .filter(|a| !a.hideout && a.seconds > 0)
                        .take(5)
                        .collect(),
                }
            })
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.started));

        let mut decision_kinds: Vec<KindTotal> = Vec::new();
        for d in &data.decisions {
            match decision_kinds.iter_mut().find(|k| k.kind == d.kind) {
                Some(k) => {
                    k.count += 1;
                    k.spent += d.spent;
                    k.got += d.got;
                    k.net = k.got - k.spent;
                }
                None => decision_kinds.push(KindTotal {
                    kind: d.kind.clone(),
                    count: 1,
                    spent: d.spent,
                    got: d.got,
                    net: d.got - d.spent,
                }),
            }
        }
        decision_kinds.sort_by(|a, b| b.net.total_cmp(&a.net));
        let mut decisions = data.decisions.clone();
        decisions.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));

        let mut known_strategies: Vec<String> = Vec::new();
        let mut by_recent: Vec<&Session> = data.sessions.iter().collect();
        by_recent.sort_by_key(|s| std::cmp::Reverse(s.id));
        for s in by_recent {
            if !known_strategies.contains(&s.strategy) {
                known_strategies.push(s.strategy.clone());
            }
        }

        let found = log_file(data.log_path.as_deref());
        Ok(Report {
            active,
            strategies,
            builds,
            latest_wealth: done
                .iter()
                .max_by_key(|s| s.ended)
                .and_then(|s| s.wealth_end),
            overall,
            sessions,
            decisions,
            decision_kinds,
            log: LogStatus {
                chosen: data.log_path.is_some() && found.is_some(),
                path: found.map(|p| p.display().to_string()),
            },
            known_strategies,
        })
    }
}

fn check_wealth(v: f64) -> Result<(), String> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err("Type an amount in divines: 0 or more.".into())
    }
}

fn active(d: &mut Data) -> Result<&mut Session, String> {
    d.sessions
        .iter_mut()
        .find(|s| s.ended.is_none())
        .ok_or_else(|| "No session is running.".into())
}

fn per_hour(gained: f64, seconds: u64) -> f64 {
    if seconds == 0 {
        0.0
    } else {
        gained / (seconds as f64 / 3600.0)
    }
}

fn earner(name: &str, sessions: &[&Session], overall: Option<&Earner>) -> Option<Earner> {
    if sessions.is_empty() {
        return None;
    }
    let seconds: u64 = sessions.iter().map(|s| s.played(0)).sum();
    let gained: f64 = sessions.iter().filter_map(|s| s.gained()).sum();
    let rate = per_hour(gained, seconds);
    let verdict = if seconds < MIN_SECONDS {
        "unsure"
    } else if gained < 0.0 {
        "losing"
    } else {
        match overall {
            Some(o) if rate >= o.per_hour => "above",
            Some(_) => "below",
            None => "above",
        }
    };
    Some(Earner {
        name: name.to_owned(),
        sessions: sessions.len(),
        seconds,
        gained,
        per_hour: rate,
        verdict,
    })
}

fn group(
    sessions: &[&Session],
    key: impl Fn(&Session) -> String,
    overall: Option<&Earner>,
) -> Vec<Earner> {
    let mut names: Vec<String> = Vec::new();
    for s in sessions {
        let k = key(s);
        if !names.contains(&k) {
            names.push(k);
        }
    }
    names
        .iter()
        .filter_map(|n| {
            let mine: Vec<&Session> = sessions.iter().copied().filter(|s| key(s) == *n).collect();
            earner(n, &mine, overall)
        })
        .collect()
}

/// Judged ones by what they earn an hour, then the rest; the top judged
/// one is marked best when more than one was judged.
fn best_first(rows: &mut [Earner]) {
    rows.sort_by(|a, b| {
        (a.verdict == "unsure")
            .cmp(&(b.verdict == "unsure"))
            .then_with(|| b.per_hour.total_cmp(&a.per_hour))
    });
    let judged = rows.iter().filter(|r| r.verdict != "unsure").count();
    if judged > 1 && rows[0].per_hour > 0.0 {
        rows[0].verdict = "best";
    }
}

fn add_area(areas: &mut Vec<Area>, entered: i64, name: String) {
    if let Some(last) = areas.last_mut() {
        // The game can log the same change twice.
        if last.name == name && (entered - last.entered).abs() <= 5 {
            return;
        }
        last.seconds = Some(entered - last.entered);
    }
    areas.push(Area {
        name,
        entered,
        seconds: None,
    });
}

/// An area change in a game log line: "2026/12/01 20:15:03 ... : You have
/// entered Burial Bog." gives the time (local, as seconds since 1970 read as
/// UTC) and "Burial Bog".
pub(crate) fn area_change(line: &str) -> Option<(i64, String)> {
    let at = line.find(": You have entered ")?;
    let name = line[at + ": You have entered ".len()..]
        .trim()
        .trim_end_matches('.');
    if name.is_empty() {
        return None;
    }
    Some((local_seconds(line.get(..19)?)?, name.to_owned()))
}

/// "2026/12/01 20:15:03" as seconds since 1970, read as if it were UTC.
fn local_seconds(stamp: &str) -> Option<i64> {
    let b = stamp.as_bytes();
    if b.len() != 19 || b[4] != b'/' || b[7] != b'/' || b[10] != b' ' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| stamp.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, s) = (n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + h * 3600 + mi * 60 + s)
}

/// Days since 1970-01-01 of a calendar date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The game log: the player's choice, or the first that exists of the
/// usual places (the standalone client, and every Steam library).
pub(crate) fn log_file(chosen: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = chosen {
        return Some(PathBuf::from(p)).filter(|p| p.is_file());
    }
    if let Ok(p) = std::env::var("MIRRORBOUND_CLIENT_LOG") {
        return Some(PathBuf::from(p)).filter(|p| p.is_file());
    }
    candidates().into_iter().find(|p| p.is_file())
}

const LOG: &str = r"Path of Exile 2\logs\Client.txt";

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in [r"C:\Program Files (x86)", r"C:\Program Files"] {
        out.push(PathBuf::from(format!(r"{root}\Grinding Gear Games\{LOG}")));
    }
    let steam = r"C:\Program Files (x86)\Steam";
    let mut libraries = vec![steam.to_owned()];
    if let Ok(vdf) = fs::read_to_string(format!(r"{steam}\steamapps\libraryfolders.vdf")) {
        libraries.extend(steam_libraries(&vdf));
    }
    for lib in libraries {
        out.push(PathBuf::from(format!(r"{lib}\steamapps\common\{LOG}")));
    }
    out
}

/// The library folders in Steam's `libraryfolders.vdf`: its `"path"` lines.
fn steam_libraries(vdf: &str) -> Vec<String> {
    vdf.lines()
        .filter_map(|line| {
            let mut parts = line.split('"').filter(|p| !p.trim().is_empty());
            (parts.next()? == "path").then(|| parts.next().map(|p| p.replace(r"\\", r"\")))?
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_area_changes_from_the_game_log() {
        let line = "2026/12/01 20:15:03 123456789 cffb0719 [INFO Client 1234] : You have entered Burial Bog.";
        let (at, name) = area_change(line).unwrap();
        assert_eq!(name, "Burial Bog");
        assert_eq!(at, local_seconds("2026/12/01 20:15:03").unwrap());
        assert_eq!(local_seconds("1970/01/01 00:00:10"), Some(10));
        assert_eq!(local_seconds("2000/03/01 00:00:00"), Some(951_868_800));
        assert!(
            area_change("2026/12/01 20:15:03 [INFO] : Connecting to instance server").is_none()
        );
        assert!(area_change("garbage : You have entered Town.").is_none());
    }

    #[test]
    fn finds_steam_libraries() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(
            steam_libraries(vdf),
            [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
    }

    #[test]
    fn times_areas_and_ignores_repeats() {
        let mut areas = Vec::new();
        add_area(&mut areas, 100, "Felled Hideout".into());
        add_area(&mut areas, 160, "Burial Bog".into());
        add_area(&mut areas, 161, "Burial Bog".into());
        add_area(&mut areas, 760, "Felled Hideout".into());
        let s = Session {
            areas,
            ..Session::default()
        };
        let times = s.area_times(Some(820));
        assert_eq!(times[0].name, "Burial Bog");
        assert_eq!(times[0].seconds, 600);
        assert_eq!(times[1].seconds, 120, "both hideout visits");
        assert_eq!(times[1].visits, 2);
        assert!(times[1].hideout);
    }

    fn journal() -> (Journal, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "bd-journal-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        (Journal::new(&dir), dir)
    }

    fn played(j: &Journal, strategy: &str, hours: f64, start: f64, end: f64) {
        j.start(strategy, None, start, 0).unwrap();
        j.change(|d| {
            let s = active(d)?;
            s.started -= (hours * 3600.0) as u64;
            Ok(())
        })
        .unwrap();
        j.end(end).unwrap();
    }

    #[test]
    fn ranks_what_earns_and_keeps_it() {
        let (j, dir) = journal();
        played(&j, "Breach maps", 2.0, 100.0, 140.0); // 20 an hour
        played(&j, "Ritual", 1.0, 140.0, 150.0); // 10 an hour
        played(&j, "Bossing", 0.5, 150.0, 190.0); // too little to judge
        played(&j, "Gambling", 1.5, 190.0, 160.0); // lost
        let r = j.report().unwrap();
        let names: Vec<_> = r
            .strategies
            .iter()
            .map(|s| (s.name.as_str(), s.verdict))
            .collect();
        assert_eq!(
            names,
            [
                ("Breach maps", "best"),
                ("Ritual", "below"),
                ("Gambling", "losing"),
                ("Bossing", "unsure")
            ]
        );
        assert!((r.strategies[0].per_hour - 20.0).abs() < 0.01);
        assert_eq!(r.latest_wealth, Some(160.0));
        assert_eq!(r.known_strategies[0], "Gambling");
        // Saved: a new journal on the same folder reads it back.
        assert_eq!(Journal::new(&dir).report().unwrap().sessions.len(), 4);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn decisions_add_up_by_kind() {
        let (j, dir) = journal();
        j.decide("craft", "Essence on a bow", 3.0, 0.0).unwrap();
        j.decide("craft", "Rings", 2.0, 9.0).unwrap();
        j.decide("flip", "Breach splinters", 10.0, 12.5).unwrap();
        assert!(j.decide("magic", "x", 1.0, 1.0).is_err());
        assert!(j.decide("craft", " ", 1.0, 1.0).is_err());
        let r = j.report().unwrap();
        let craft = r.decision_kinds.iter().find(|k| k.kind == "craft").unwrap();
        assert_eq!((craft.count, craft.net), (2, 4.0));
        assert_eq!(r.decision_kinds[0].kind, "craft", "best net first");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_new_log_lines_into_the_running_session() {
        let (j, dir) = journal();
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("Client.txt");
        fs::write(
            &log,
            "2026/12/01 20:00:00 1 a [INFO Client 1] : You have entered Old Place.\n",
        )
        .unwrap();
        j.set_log(Some(log.display().to_string())).unwrap();
        j.start("Maps", Some("Twister".into()), 10.0, 0).unwrap();
        let mut f = fs::OpenOptions::new().append(true).open(&log).unwrap();
        use std::io::Write as _;
        writeln!(
            f,
            "2026/12/01 20:01:00 1 a [INFO Client 1] : You have entered Felled Hideout."
        )
        .unwrap();
        writeln!(
            f,
            "2026/12/01 20:02:00 1 a [INFO Client 1] : You have entered Burial Bog."
        )
        .unwrap();
        write!(f, "2026/12/01 20:09:00 1 a [INFO Client 1] : You have ent").unwrap();
        j.poll();
        let areas = j.report().unwrap().active.unwrap().areas;
        let names: Vec<_> = areas.iter().map(|a| a.name.as_str()).collect();
        assert!(names.contains(&"Burial Bog") && names.contains(&"Felled Hideout"));
        assert!(
            !names.contains(&"Old Place"),
            "lines from before the session are not read"
        );
        writeln!(f, "ered Felled Hideout.").unwrap();
        j.poll();
        j.end(12.0).unwrap();

        // A session started before the log could be found: from the first
        // read on, every line is kept (each read used to start again from
        // the end of the file, missing everything).
        j.start("Ritual", None, 12.0, 0).unwrap();
        j.change(|d| {
            active(d)?.log_offset = None;
            Ok(())
        })
        .unwrap();
        j.poll();
        writeln!(
            f,
            "2026/12/01 20:20:00 1 a [INFO Client 1] : You have entered Willow."
        )
        .unwrap();
        j.poll();
        writeln!(
            f,
            "2026/12/01 20:30:00 1 a [INFO Client 1] : You have entered Felled Hideout."
        )
        .unwrap();
        j.poll();
        let areas = j.report().unwrap().active.unwrap().areas;
        assert!(
            areas.iter().any(|a| a.name == "Willow" && a.seconds == 600),
            "{areas:?}"
        );
        let s = &j.report().unwrap().sessions[0];
        assert_eq!(s.areas[0].name, "Burial Bog");
        assert_eq!(s.areas[0].seconds, 420);
        fs::remove_dir_all(dir).unwrap();
    }
}
