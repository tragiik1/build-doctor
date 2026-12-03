//! Campaign routes: a guide's steps on the overlay, one at a time, so the
//! player always knows what to do next.
//!
//! A step ends one of two ways. When it names the zone that follows it
//! (`-> The Grelwood`), entering that zone ends it: the game writes every
//! zone change to its log, which is read here. Everything else (a boss, an
//! item picked up) the game does not log, so the player ends it with the
//! next-step hotkey. A zone visited more than once in the route (the town)
//! only ends the step that names it, so a trip to town to sell never skips
//! ahead; a zone visited once ends every step up to it, and any permanent
//! bonus among the steps skipped is flagged.
//!
//! Each run's split times are kept, with the best finished run for
//! comparison. Routes are plain text (see [`parse`]): the bundled ones, and
//! the player's own in `routes/` under the data folder.

use std::collections::HashMap;
use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::journal::area_change;

/// Routes that come with the app.
const BUNDLED: &[(&str, &str)] = &[("act1", include_str!("../routes/act1.route"))];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub id: String,
    pub name: String,
    /// Who the route is from.
    pub source: Option<String>,
    pub link: Option<String>,
    pub steps: Vec<Step>,
    /// Comes with the app (cannot be removed).
    pub bundled: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// The zone or part of the route it belongs to.
    pub section: String,
    pub text: String,
    /// A permanent bonus the step gives (+30 Spirit).
    pub reward: Option<String>,
    /// Entering this zone ends the step.
    pub until: Option<String>,
}

/// Reads a route from text:
///
/// ```text
/// # Act 1 in 30 minutes          the route's name
/// source: GuyThatDies            who it is from (optional)
/// link: https://…                where (optional)
/// ## The Riverbank               a section (zone) for the steps after it
/// Kill the Bloated Miller -> Clearfell Encampment
/// Kill Beira | +10% Cold Resistance
/// ```
///
/// A step is one line: what to do, then optionally `| bonus` (a permanent
/// bonus it gives) and `-> Zone` (entering that zone ends it). Blank lines
/// and lines starting with `//` are ignored.
pub fn parse(id: &str, text: &str, bundled: bool) -> Result<Route, String> {
    let mut route = Route {
        id: id.to_owned(),
        name: String::new(),
        source: None,
        link: None,
        steps: Vec::new(),
        bundled,
    };
    let mut section = String::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            rest.trim().clone_into(&mut section);
        } else if let Some(rest) = line.strip_prefix("# ") {
            rest.trim().clone_into(&mut route.name);
        } else if let Some(rest) = line.strip_prefix("source:") {
            route.source = Some(rest.trim().to_owned()).filter(|s| !s.is_empty());
        } else if let Some(rest) = line.strip_prefix("link:") {
            let link = rest.trim();
            if !link.starts_with("https://") {
                return Err(format!("Line {}: a link starts with https://", n + 1));
            }
            route.link = Some(link.to_owned());
        } else {
            let (rest, until) = match line.rsplit_once("->") {
                Some((rest, zone)) => {
                    (rest, Some(zone.trim().to_owned()).filter(|z| !z.is_empty()))
                }
                None => (line, None),
            };
            let (text, reward) = match rest.split_once('|') {
                Some((text, reward)) => (
                    text,
                    Some(reward.trim().to_owned()).filter(|r| !r.is_empty()),
                ),
                None => (rest, None),
            };
            let text = text.trim();
            if text.is_empty() {
                return Err(format!("Line {}: a step needs something to do", n + 1));
            }
            route.steps.push(Step {
                section: section.clone(),
                text: text.to_owned(),
                reward,
                until,
            });
        }
    }
    if route.name.is_empty() {
        return Err("Give the route a name on a line starting with # ".into());
    }
    if route.steps.is_empty() {
        return Err("The route has no steps.".into());
    }
    Ok(route)
}

/// Zone names as the game writes them, compared without case.
fn same_zone(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// One run through a route.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Run {
    route: String,
    /// Unix seconds.
    started: u64,
    /// The step being done; the route's length once finished.
    index: usize,
    /// When each step ended, in seconds from the start.
    done: Vec<Option<u64>>,
    /// Steps with a bonus that ended without being ticked (a later zone was
    /// entered first).
    skipped: Vec<usize>,
    finished: Option<u64>,
    /// Bytes of the game log read so far.
    log_offset: Option<u64>,
    /// The latest skip: when (seconds from the start) and which steps, so
    /// the overlay can ask about them for a moment.
    last_skip: Option<(u64, Vec<usize>)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    run: Option<Run>,
    /// The best finished run of each route: when each step ended.
    best: HashMap<String, Vec<u64>>,
}

/// What the overlay and the Campaign page show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub routes: Vec<RouteInfo>,
    pub run: Option<RunView>,
    /// The game log, when found (zones are not followed without it).
    pub log: Option<String>,
    /// Monster level of each zone the routes name, from Path of Building's
    /// world-area data (towns left out).
    pub levels: HashMap<String, u32>,
    /// The next and back keys the player chose (set by the app).
    pub keys: [String; 2],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteInfo {
    pub id: String,
    pub name: String,
    pub source: Option<String>,
    pub link: Option<String>,
    pub steps: usize,
    pub bundled: bool,
    /// The best finished time, in seconds.
    pub best: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    pub route: Route,
    pub started: u64,
    pub index: usize,
    pub done: Vec<Option<u64>>,
    pub best: Option<Vec<u64>>,
    pub skipped: Vec<usize>,
    /// The latest skip: when (seconds from the start) and which steps.
    pub last_skip: Option<(u64, Vec<usize>)>,
    pub finished: Option<u64>,
    /// Seconds since the start (the final time once finished).
    pub elapsed: u64,
}

pub struct Routes {
    dir: PathBuf,
    state: PathBuf,
    stored: Mutex<Stored>,
    levels: std::sync::OnceLock<HashMap<String, u32>>,
}

/// Zone levels by name from Path of Building's `WorldAreas.lua`: the first
/// area of each name (the campaign comes first), towns, hideouts and the
/// world map left out.
pub fn zone_levels(world_areas: &str) -> HashMap<String, u32> {
    let mut out = HashMap::new();
    for block in world_areas.split("worldAreas[\"").skip(1) {
        let Some((key, body)) = block.split_once("\"]") else {
            continue;
        };
        if key.contains("town") || key.contains("Hideout") || key.contains("WorldMap") {
            continue;
        }
        let field = |name: &str| {
            let at = body.find(&format!("\n\t{name} = "))? + name.len() + 5;
            let rest = &body[at..];
            match rest.strip_prefix('"') {
                Some(text) => Some(text[..text.find('"')?].to_owned()),
                None => Some(rest[..rest.find(',')?].trim().to_owned()),
            }
        };
        if let (Some(name), Some(Ok(level))) =
            (field("baseName"), field("level").map(|l| l.parse()))
        {
            out.entry(name).or_insert(level);
        }
    }
    out
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Run {
    fn new(route: &Route, at: u64, log_offset: Option<u64>) -> Self {
        Self {
            route: route.id.clone(),
            started: at,
            index: 0,
            done: vec![None; route.steps.len()],
            skipped: Vec::new(),
            finished: None,
            log_offset,
            last_skip: None,
        }
    }

    /// Ends the steps from the current one to `last`, at `at`.
    fn complete_through(&mut self, route: &Route, last: usize, at: u64, skipping: bool) {
        let elapsed = at.saturating_sub(self.started);
        let mut skipped = Vec::new();
        for i in self.index..=last.min(route.steps.len().saturating_sub(1)) {
            if skipping && i < last && route.steps[i].reward.is_some() {
                skipped.push(i);
            }
            self.done[i] = Some(elapsed);
        }
        if !skipped.is_empty() {
            self.skipped.extend(&skipped);
            self.last_skip = Some((elapsed, skipped));
        }
        self.index = last + 1;
        if self.index >= route.steps.len() {
            self.index = route.steps.len();
            self.finished = Some(elapsed);
        }
    }

    fn next(&mut self, route: &Route, at: u64) {
        if self.finished.is_none() {
            let index = self.index;
            self.complete_through(route, index, at, false);
        }
    }

    fn back(&mut self) {
        if self.index == 0 {
            return;
        }
        self.index -= 1;
        self.done[self.index] = None;
        self.finished = None;
        self.skipped.retain(|s| *s < self.index);
        if let Some((_, steps)) = &mut self.last_skip {
            steps.retain(|s| *s < self.index);
        }
    }

    /// The player says they did get the bonus of skipped step `i`.
    fn confirm(&mut self, i: usize) {
        self.skipped.retain(|s| *s != i);
        if let Some((_, steps)) = &mut self.last_skip {
            steps.retain(|s| *s != i);
        }
    }

    /// The player entered `zone`.
    fn entered(&mut self, route: &Route, zone: &str, at: u64) {
        if self.finished.is_some() {
            return;
        }
        let ends = |s: &Step| s.until.as_deref().is_some_and(|u| same_zone(u, zone));
        if route.steps.get(self.index).is_some_and(ends) {
            let index = self.index;
            self.complete_through(route, index, at, false);
            return;
        }
        let Some(j) = (self.index..route.steps.len()).find(|&j| ends(&route.steps[j])) else {
            return;
        };
        // A zone the route visits once marks progress wherever it is ahead.
        // One it visits again (the town) can be entered at any time, so it
        // only ends the key steps the player forgot to tick right before
        // it, never steps that wait for a zone of their own.
        let visits = route.steps.iter().filter(|s| ends(s)).count();
        let only_key_steps_between = route.steps[self.index..j].iter().all(|s| s.until.is_none());
        if visits == 1 || only_key_steps_between {
            self.complete_through(route, j, at, true);
        }
    }
}

impl Routes {
    pub fn new(data_root: &Path) -> Self {
        let state = data_root.join("route.json");
        let stored = fs::read_to_string(&state)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            dir: data_root.join("routes"),
            state,
            stored: Mutex::new(stored),
            levels: std::sync::OnceLock::new(),
        }
    }

    /// Every route: the bundled ones, then the player's.
    pub fn all(&self) -> Vec<Route> {
        let mut out: Vec<Route> = BUNDLED
            .iter()
            .filter_map(|(id, text)| parse(id, text, true).ok())
            .collect();
        let mut mine: Vec<Route> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let id = path
                    .file_name()?
                    .to_str()?
                    .strip_suffix(".route")?
                    .to_owned();
                parse(&id, &fs::read_to_string(&path).ok()?, false).ok()
            })
            .collect();
        mine.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(mine);
        out
    }

    fn find(&self, id: &str) -> Option<Route> {
        self.all().into_iter().find(|r| r.id == id)
    }

    fn change<T>(&self, f: impl FnOnce(&mut Stored) -> Result<T, String>) -> Result<T, String> {
        let mut stored = self.stored.lock().map_err(|e| e.to_string())?;
        let mut copy = stored.clone();
        let out = f(&mut copy)?;
        save(&self.state, &copy)?;
        *stored = copy;
        Ok(out)
    }

    /// Starts `id` from its first step. `log` is the game log, read from its
    /// end on.
    pub fn start(&self, id: &str, log: Option<&Path>) -> Result<(), String> {
        let route = self.find(id).ok_or("That route is gone.")?;
        let offset = log.and_then(|p| fs::metadata(p).ok()).map(|m| m.len());
        self.change(|s| {
            s.run = Some(Run::new(&route, now(), offset));
            Ok(())
        })
    }

    pub fn stop(&self) -> Result<(), String> {
        self.change(|s| {
            s.run = None;
            Ok(())
        })
    }

    pub fn next(&self) -> Result<(), String> {
        self.step(|run, route| run.next(route, now()))
    }

    pub fn back(&self) -> Result<(), String> {
        self.step(|run, _| run.back())
    }

    pub fn confirm(&self, step: usize) -> Result<(), String> {
        self.step(|run, _| run.confirm(step))
    }

    fn step(&self, f: impl FnOnce(&mut Run, &Route)) -> Result<(), String> {
        let id = self.running().ok_or("No route is running.")?;
        let route = self.find(&id).ok_or("That route is gone.")?;
        self.change(|s| {
            let run = s.run.as_mut().ok_or("No route is running.")?;
            f(run, &route);
            keep_best(s, &route);
            Ok(())
        })
    }

    /// The running route's id.
    pub fn running(&self) -> Option<String> {
        let stored = self.stored.lock().ok()?;
        stored.run.as_ref().map(|r| r.route.clone())
    }

    /// Reads the zones entered in the game log `log` since the last read;
    /// true when the run moved.
    pub fn poll(&self, log: Option<&Path>) -> bool {
        let Some(id) = self.running() else {
            return false;
        };
        let Some(route) = self.find(&id) else {
            return false;
        };
        let Some(path) = log else {
            return false;
        };
        let Ok(mut stored) = self.stored.lock() else {
            return false;
        };
        let Some(run) = stored.run.as_mut().filter(|r| r.finished.is_none()) else {
            return false;
        };
        let Some((zones, offset)) = read_zones(path, run.log_offset) else {
            return false;
        };
        let before = (run.index, run.log_offset);
        run.log_offset = Some(offset);
        let at = now();
        for zone in &zones {
            run.entered(&route, zone, at);
        }
        let moved = run.index != before.0;
        if moved || run.log_offset != before.1 {
            keep_best(&mut stored, &route);
            let _ = save(&self.state, &stored);
        }
        moved
    }

    pub fn import(&self, text: &str) -> Result<String, String> {
        let name = parse("new", text, false)?.name;
        let mut id: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        id = id
            .split('-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        if id.is_empty() || BUNDLED.iter().any(|(b, _)| *b == id) {
            id = format!("route-{id}");
        }
        fs::create_dir_all(&self.dir).map_err(|e| format!("Cannot save the route: {e}"))?;
        fs::write(self.dir.join(format!("{id}.route")), text)
            .map_err(|e| format!("Cannot save the route: {e}"))?;
        Ok(id)
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if BUNDLED.iter().any(|(b, _)| *b == id) {
            return Err("Routes that come with the app cannot be removed.".into());
        }
        if self.running().as_deref() == Some(id) {
            self.stop()?;
        }
        let path = self.dir.join(format!("{id}.route"));
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Cannot remove the route: {e}")),
        }
    }

    /// `world_areas` is Path of Building's `WorldAreas.lua`, when installed:
    /// read once, for the zone levels.
    pub fn view(&self, log: Option<&Path>, world_areas: Option<&Path>) -> View {
        let levels = match self.levels.get() {
            Some(levels) => levels.clone(),
            None => match world_areas.and_then(|p| fs::read_to_string(p).ok()) {
                Some(text) => self.levels.get_or_init(|| zone_levels(&text)).clone(),
                None => HashMap::new(),
            },
        };
        let stored = self.stored.lock().map(|s| s.clone()).unwrap_or_default();
        let routes = self.all();
        let at = now();
        let run = stored.run.as_ref().and_then(|run| {
            let route = routes.iter().find(|r| r.id == run.route)?.clone();
            Some(RunView {
                best: stored.best.get(&route.id).cloned(),
                started: run.started,
                index: run.index,
                done: run.done.clone(),
                skipped: run.skipped.clone(),
                last_skip: run.last_skip.clone(),
                finished: run.finished,
                elapsed: run
                    .finished
                    .unwrap_or_else(|| at.saturating_sub(run.started)),
                route,
            })
        });
        View {
            keys: Default::default(),
            routes: routes
                .iter()
                .map(|r| RouteInfo {
                    best: stored.best.get(&r.id).and_then(|b| b.last().copied()),
                    id: r.id.clone(),
                    name: r.name.clone(),
                    source: r.source.clone(),
                    link: r.link.clone(),
                    steps: r.steps.len(),
                    bundled: r.bundled,
                })
                .collect(),
            run,
            log: log.map(|p| p.display().to_string()),
            levels: routes
                .iter()
                .flat_map(|r| &r.steps)
                .filter_map(|s| Some((s.section.clone(), *levels.get(&s.section)?)))
                .collect(),
        }
    }
}

/// A finished run faster than the best (or the first) becomes the best.
fn keep_best(stored: &mut Stored, route: &Route) {
    let Some(run) = stored.run.as_ref() else {
        return;
    };
    let Some(total) = run.finished else {
        return;
    };
    let faster = stored
        .best
        .get(&route.id)
        .and_then(|b| b.last())
        .is_none_or(|best| total < *best);
    if faster && run.done.len() == route.steps.len() {
        let times: Option<Vec<u64>> = run.done.iter().copied().collect();
        if let Some(times) = times {
            stored.best.insert(route.id.clone(), times);
        }
    }
}

fn save(path: &Path, stored: &Stored) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Cannot save the route: {e}"))?;
    }
    let text = serde_json::to_string(stored).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("Cannot save the route: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Cannot save the route: {e}"))
}

/// The zones entered in the game log after `offset` (whole lines only), and
/// where reading stopped. With no offset yet, reading starts at the end.
fn read_zones(path: &Path, offset: Option<u64>) -> Option<(Vec<String>, u64)> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let Some(mut offset) = offset else {
        return Some((Vec::new(), len));
    };
    if len < offset {
        offset = 0;
    }
    if len == offset {
        return Some((Vec::new(), offset));
    }
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.take(8 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
    let Some(last) = bytes.iter().rposition(|b| *b == b'\n') else {
        return Some((Vec::new(), offset));
    };
    let zones = String::from_utf8_lossy(&bytes[..=last])
        .lines()
        .filter_map(area_change)
        .map(|(_, name)| name)
        .collect();
    Some((zones, offset + last as u64 + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTE: &str = "# Test route\nsource: Someone\n## Riverbank\nKill the Miller -> Clearfell Encampment\n## Town\nTalk to Renly -> Clearfell\n## Clearfell\nTake the campfire gem\nKill Beira | +10% Cold Resistance\nOptional: the Devourer -> The Grelwood\n## The Grelwood\nKill Areagne -> Clearfell Encampment\nTown again -> The Red Vale\n";

    fn route() -> Route {
        parse("t", ROUTE, false).unwrap()
    }

    #[test]
    fn reads_routes() {
        let r = route();
        assert_eq!(r.name, "Test route");
        assert_eq!(r.source.as_deref(), Some("Someone"));
        assert_eq!(r.steps.len(), 7);
        assert_eq!(r.steps[3].reward.as_deref(), Some("+10% Cold Resistance"));
        assert_eq!(r.steps[3].until, None);
        assert_eq!(r.steps[4].until.as_deref(), Some("The Grelwood"));
        assert_eq!(r.steps[4].section, "Clearfell");
        assert!(parse("x", "no name", false).is_err());
        assert!(parse("x", "# Name only", false).is_err());
        assert!(parse("x", "# N\nlink: http://x\nStep", false).is_err());
    }

    #[test]
    fn the_bundled_routes_read_and_name_real_zones() {
        // Every zone the bundled routes wait for, as the game writes it
        // (Path of Building's world-area data, Act 1).
        let act1 = [
            "Clearfell Encampment",
            "The Riverbank",
            "Clearfell",
            "Mud Burrow",
            "The Grelwood",
            "The Red Vale",
            "The Grim Tangle",
            "Cemetery of the Eternals",
            "Mausoleum of the Praetor",
            "Tomb of the Consort",
            "Hunting Grounds",
            "Freythorn",
            "Ogham Farmlands",
            "Ogham Village",
            "The Manor Ramparts",
            "Ogham Manor",
        ];
        for (id, text) in BUNDLED {
            let r = parse(id, text, true).unwrap();
            for s in &r.steps {
                if let Some(z) = &s.until {
                    assert!(act1.contains(&z.as_str()), "{id}: unknown zone {z}");
                }
            }
            assert!(r.steps.iter().filter(|s| s.reward.is_some()).count() >= 5);
        }
    }

    #[test]
    fn zones_end_steps_and_keys_end_the_rest() {
        let r = route();
        let mut run = Run::new(&r, 1000, Some(0));
        run.entered(&r, "Clearfell Encampment", 1060);
        assert_eq!((run.index, run.done[0]), (1, Some(60)));
        run.entered(&r, "clearfell", 1090);
        assert_eq!(run.index, 2, "names compare without case");
        run.next(&r, 1100);
        run.next(&r, 1200);
        assert_eq!(run.index, 4);
        run.entered(&r, "The Grelwood", 1300);
        assert_eq!(run.index, 5);
        assert!(run.skipped.is_empty(), "Beira was ticked");
        run.back();
        assert_eq!((run.index, run.done[4]), (4, None));
    }

    #[test]
    fn a_trip_to_town_never_skips_ahead() {
        let r = route();
        let mut run = Run::new(&r, 0, Some(0));
        run.entered(&r, "Clearfell Encampment", 10);
        run.entered(&r, "Clearfell", 20);
        assert_eq!(run.index, 2);
        // Portal to town to sell, mid-Clearfell: the town is visited more
        // than once in the route, so nothing ends.
        run.entered(&r, "Clearfell Encampment", 30);
        assert_eq!(run.index, 2);
    }

    #[test]
    fn a_repeated_zone_ends_forgotten_key_steps_right_before_it() {
        let text = "# R\n## Town\nGive Una her Lute | +2 points\nTrade the rune -> Ogham Village\n## Village\nTools -> Clearfell Encampment\nKill the Executioner -> Ogham Village\n";
        let r = parse("r", text, false).unwrap();
        let mut run = Run::new(&r, 0, Some(0));
        run.entered(&r, "Ogham Village", 50);
        assert_eq!(
            run.index, 2,
            "the Lute step was forgotten, not skipped by a portal"
        );
        assert_eq!(run.skipped, [0], "and its bonus is flagged");
    }

    #[test]
    fn a_later_zone_ends_the_steps_before_it_and_flags_bonuses() {
        let r = route();
        let mut run = Run::new(&r, 0, Some(0));
        run.entered(&r, "Clearfell Encampment", 10);
        run.entered(&r, "Clearfell", 20);
        // Straight to the Grelwood without ticking anything.
        run.entered(&r, "The Grelwood", 300);
        assert_eq!(run.index, 5);
        assert_eq!(run.skipped, [3], "Beira's bonus was not ticked");
        assert_eq!(run.done[2], Some(300));
        assert_eq!(run.last_skip, Some((300, vec![3])));
        // "I got it": the question goes.
        run.confirm(3);
        assert!(run.skipped.is_empty());
        assert_eq!(run.last_skip, Some((300, vec![])));
    }

    #[test]
    fn plays_act_1_like_a_player() {
        let r = parse("act1", BUNDLED[0].1, true).unwrap();
        let mut run = Run::new(&r, 0, Some(0));
        let mut at = 0;
        for i in 0..r.steps.len() {
            assert_eq!(run.index, i, "stuck or ahead before: {}", r.steps[i].text);
            let step = &r.steps[i];
            at += 60;
            // Detours a real run has: a portal to town to sell mid-zone,
            // walking back through a zone already done.
            if step.text.starts_with("Areagne") {
                run.entered(&r, "Clearfell Encampment", at);
                run.entered(&r, "The Grelwood", at);
            }
            if step.text.starts_with("Back to the cemetery gate") {
                run.entered(&r, "Cemetery of the Eternals", at);
            }
            if step.text.starts_with("Finn") {
                run.entered(&r, "Hunting Grounds", at);
            }
            assert_eq!(run.index, i, "a detour moved the route: {}", step.text);
            match &step.until {
                Some(zone) => run.entered(&r, zone, at),
                None => run.next(&r, at),
            }
        }
        assert!(run.finished.is_some());
        assert!(run.skipped.is_empty(), "{:?}", run.skipped);
    }

    #[test]
    fn finishing_keeps_the_best_run() {
        let dir = std::env::temp_dir().join(format!("mb-route-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let routes = Routes::new(&dir);
        let id = routes.import(ROUTE).unwrap();
        assert_eq!(id, "test-route");
        routes.start(&id, None).unwrap();
        for _ in 0..7 {
            routes.next().unwrap();
        }
        let view = routes.view(None, None);
        let run = view.run.unwrap();
        assert_eq!(run.index, 7);
        assert!(run.finished.is_some());
        assert_eq!(run.best.as_ref().map(Vec::len), Some(7));
        let mine = view.routes.iter().find(|r| r.id == id).unwrap();
        assert!(mine.best.is_some() && !mine.bundled);
        // Kept on disk.
        assert!(Routes::new(&dir).view(None, None).run.is_some());
        routes.remove(&id).unwrap();
        assert!(Routes::new(&dir).view(None, None).run.is_none());
        assert!(routes.remove("act1").is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_zone_levels_from_path_of_buildings_data() {
        let lua = "worldAreas[\"G1_town\"] = {\n\tname = \"Clearfell Encampment (Act 1)\",\n\tbaseName = \"Clearfell Encampment\",\n\tlevel = 15,\n}\nworldAreas[\"G1_4\"] = {\n\tname = \"The Grelwood (Act 1)\",\n\tbaseName = \"The Grelwood\",\n\tdescription = \"Forest, of the Old Magicks\",\n\tlevel = 4,\n}\nworldAreas[\"C_G1_4\"] = {\n\tbaseName = \"The Grelwood\",\n\tlevel = 48,\n}\n";
        let levels = zone_levels(lua);
        assert_eq!(levels.get("The Grelwood"), Some(&4), "the campaign's first");
        assert_eq!(levels.get("Clearfell Encampment"), None, "towns left out");
        // The real file, when Path of Building is installed here.
        if let Ok(dir) = std::env::var("MIRRORBOUND_POB_DIR") {
            let text = fs::read_to_string(Path::new(&dir).join("src/Data/WorldAreas.lua")).unwrap();
            let real = zone_levels(&text);
            assert_eq!(real.get("Freythorn"), Some(&11));
            assert_eq!(real.get("Ogham Manor"), Some(&15));
        }
    }

    #[test]
    fn reads_only_new_whole_lines_of_the_log() {
        let dir = std::env::temp_dir().join(format!("mb-routelog-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("Client.txt");
        fs::write(
            &log,
            "2026/12/01 20:00:00 1 a [INFO Client 1] : You have entered Old.\n",
        )
        .unwrap();
        let (zones, offset) = read_zones(&log, None).unwrap();
        assert!(zones.is_empty(), "no offset yet: start at the end");
        use std::io::Write as _;
        let mut f = fs::OpenOptions::new().append(true).open(&log).unwrap();
        writeln!(
            f,
            "2026/12/01 20:01:00 1 a [INFO Client 1] : You have entered The Grelwood."
        )
        .unwrap();
        write!(f, "2026/12/01 20:02:00 1 a [INFO Client 1] : You have ent").unwrap();
        let (zones, next) = read_zones(&log, Some(offset)).unwrap();
        assert_eq!(zones, ["The Grelwood"]);
        writeln!(f, "ered The Red Vale.").unwrap();
        let (zones, _) = read_zones(&log, Some(next)).unwrap();
        assert_eq!(zones, ["The Red Vale"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
