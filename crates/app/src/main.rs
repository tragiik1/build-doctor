//! Mirrorbound desktop app: a window over the `analysis` crate.
//!
//! The interface (`ui/`) only presents what these commands return; every
//! number comes from Path of Building through `analysis`. Engines are
//! started once, on the first build, and kept warm for later actions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod journal;
mod key;
mod library;
mod mouse;
mod overlay;
mod pob_builds;
mod route;
mod settings;
mod update;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use analysis::{
    Brief, Diagnosis, Gear, Goal, ItemCheck, Overview, Plan, PlanOptions, PlanProgress, Realistic,
    SlotValues, TradeOptions,
};
use assistant::{Answer, Bench, Client, Conversation, Progress};
use pob::{DataDir, Pool};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

pub(crate) struct AppState {
    data: DataDir,
    /// Builds kept from earlier sessions.
    library: library::Library,
    /// Item art, kept once fetched.
    icons: Arc<icons::Icons>,
    /// What the player tried and what it earned.
    journal: Arc<journal::Journal>,
    /// The app's own settings (closing to the tray).
    settings: Arc<settings::Settings>,
    /// Campaign routes and the run in progress.
    routes: Arc<route::Routes>,
    /// Results of builds opened this session, by the build's exact XML, so
    /// opening one again (or reloading an unchanged file) is instant. PoB's
    /// results for a build are deterministic.
    cache: Mutex<Vec<(String, Cached)>>,
    /// Whether the in-game overlay checks copied items.
    overlay_on: AtomicBool,
    pool: Mutex<Option<Arc<Pool>>>,
    /// The loaded build, as the user gave it.
    build: Mutex<Option<String>>,
    /// Gear values measured for the loaded build, by slot.
    gear: Mutex<HashMap<String, SlotValues>>,
    /// The latest results for the loaded build, for the coach.
    results: Mutex<Results>,
    /// Counts build loads, so work started for an earlier build is not
    /// kept for the current one.
    loads: AtomicU64,
    cancel: Arc<AtomicBool>,
    /// The AI coach's conversation, with the build load it is about.
    conversation: Arc<Mutex<Option<(u64, Conversation)>>>,
    stop_answer: Arc<AtomicBool>,
    /// Overlay hotkeys Windows would not give the app (another program, or
    /// another copy of the app, holds them).
    hotkeys_taken: Mutex<Vec<&'static str>>,
}

type CommandResult<T> = Result<T, String>;

/// What the coach builds its brief from.
#[derive(Default)]
struct Results {
    overview: Option<Overview>,
    diagnosis: Option<Diagnosis>,
    realistic: Option<Realistic>,
}

/// What a build's results are kept as for the session.
#[derive(Default, Clone)]
struct Cached {
    overview: Option<Overview>,
    diagnosis: Option<Diagnosis>,
    /// With no condition kept.
    realistic: Option<Realistic>,
    gear: HashMap<String, SlotValues>,
    /// The Build page's fixes (with the passive tree once it is searched).
    fixes: Option<analysis::Fixes>,
}

/// Builds whose results are kept for the session.
const CACHED_BUILDS: usize = 8;

/// The cache key of a build: its XML's SHA-256.
fn build_key(xml: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(xml.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl AppState {
    /// Keeps `store`'s result if no other build was loaded since `load`.
    fn keep(&self, load: u64, store: impl FnOnce(&mut Results)) -> CommandResult<()> {
        let mut results = self.results.lock().map_err(|e| e.to_string())?;
        if self.loads.load(Ordering::SeqCst) == load {
            store(&mut results);
        }
        Ok(())
    }

    /// The session's results for `xml`.
    fn cached(&self, xml: &str) -> Cached {
        let key = build_key(xml);
        self.cache
            .lock()
            .ok()
            .and_then(|c| c.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone()))
            .unwrap_or_default()
    }

    /// Adds to the session's results for `xml`, newest last.
    fn remember(&self, xml: &str, update: impl FnOnce(&mut Cached)) {
        let key = build_key(xml);
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };
        let mut entry = match cache.iter().position(|(k, _)| *k == key) {
            Some(i) => cache.remove(i).1,
            None => Cached::default(),
        };
        update(&mut entry);
        cache.push((key, entry));
        if cache.len() > CACHED_BUILDS {
            cache.remove(0);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineStatus {
    installed: Option<String>,
    pinned: &'static str,
}

#[tauri::command]
fn engine_status(state: State<'_, AppState>) -> EngineStatus {
    EngineStatus {
        installed: state
            .data
            .install(pob::PINNED_VERSION)
            .ok()
            .map(|i| i.version().to_string()),
        pinned: pob::PINNED_VERSION,
    }
}

#[tauri::command]
async fn install_engine(app: AppHandle, state: State<'_, AppState>) -> CommandResult<String> {
    let dir = state.data.pob_dir();
    blocking(move || {
        let progress = |p: pob::InstallProgress| {
            let _ = app.emit("install-progress", p);
        };
        let install =
            pob::Install::download(&format!("v{}", pob::PINNED_VERSION), &dir, &progress)?;
        Ok(install.version().to_string())
    })
    .await
}

#[tauri::command]
async fn load_build(state: State<'_, AppState>, input: String) -> CommandResult<Overview> {
    let xml = blocking(move || Ok(pob::input::read_build(&input)?)).await?;
    open_xml(&state, xml, true).await
}

/// A kept build, by its id from `saved_builds`.
#[tauri::command]
async fn open_saved(state: State<'_, AppState>, id: String) -> CommandResult<Overview> {
    let xml = state.library.read(&id)?;
    open_xml(&state, xml, true).await
}

/// The example build ([`EXAMPLE`]), not kept with the player's builds.
#[tauri::command]
async fn load_example(state: State<'_, AppState>) -> CommandResult<Overview> {
    open_xml(&state, EXAMPLE.to_owned(), false).await
}

/// The builds saved in Path of Building's own folder, last saved first.
#[tauri::command]
async fn pob_builds() -> CommandResult<pob_builds::PobFolder> {
    blocking(|| Ok(pob_builds::list(pob_builds::folder().as_deref()))).await
}

/// A build from Path of Building's folder, by its path from `pob_builds`.
/// Read fresh each time, so a build edited in Path of Building is current;
/// not copied to the kept builds, since the file is already the player's.
#[tauri::command]
async fn open_pob_build(state: State<'_, AppState>, path: String) -> CommandResult<PobOpened> {
    let dir = pob_builds::folder().ok_or("Path of Building's builds folder was not found.")?;
    let (xml, saved) = blocking(move || Ok(pob_builds::read(&dir, &path)?)).await?;
    Ok(PobOpened {
        overview: open_xml(&state, xml, false).await?,
        saved,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PobOpened {
    overview: Overview,
    /// Unix time the file was last saved, to notice a later save.
    saved: u64,
}

/// When a build in Path of Building's folder was last saved: the app asks
/// when it gets focus, to offer a reload after the player saved in PoB.
#[tauri::command]
async fn pob_build_saved(path: String) -> CommandResult<u64> {
    let dir = pob_builds::folder().ok_or("Path of Building's builds folder was not found.")?;
    blocking(move || Ok(pob_builds::saved(&dir, &path)?)).await
}

/// Art for each item or base type in `names` (from poe2db.tw, kept once
/// fetched), as `data:` URLs; none when poe2db has no art for it. Lookups
/// not yet kept are made one after another, a moment apart.
#[tauri::command]
async fn item_icons(
    state: State<'_, AppState>,
    names: Vec<String>,
) -> CommandResult<HashMap<String, Option<String>>> {
    let icons = Arc::clone(&state.icons);
    blocking(move || {
        let mut out = HashMap::new();
        for name in names.into_iter().take(40) {
            if out.contains_key(&name) {
                continue;
            }
            let mut fetched = false;
            let icon = icons.get(&name, &mut fetched);
            if fetched {
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            out.insert(name, icon);
        }
        Ok(out)
    })
    .await
}

/// Turns the in-game overlay's item checks on or off.
#[tauri::command]
fn set_overlay(state: State<'_, AppState>, on: bool) {
    state.overlay_on.store(on, Ordering::SeqCst);
}

/// What the overlay's build card shows: the open build's overview, the
/// coach's plan when the diagnosis is in, and the resistances below their
/// maximum (by element), from the diagnosis.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayBuild {
    overview: Overview,
    brief: Option<Brief>,
    below_max: Vec<String>,
}

#[tauri::command]
fn overlay_build(state: State<'_, AppState>) -> CommandResult<Option<OverlayBuild>> {
    let r = state.results.lock().map_err(|e| e.to_string())?;
    let Some(overview) = r.overview.clone() else {
        return Ok(None);
    };
    let below_max = r
        .diagnosis
        .iter()
        .flat_map(|d| &d.findings)
        .filter_map(|f| {
            f.title
                .split_once(" resistance ")
                .map(|(e, _)| e.to_owned())
        })
        .collect();
    Ok(Some(OverlayBuild {
        brief: r
            .diagnosis
            .as_ref()
            .map(|d| analysis::brief(&overview, d, r.realistic.as_ref())),
        overview,
        below_max,
    }))
}

/// The builds kept from earlier, last opened first.
#[tauri::command]
fn saved_builds(state: State<'_, AppState>) -> Vec<library::Saved> {
    state.library.list()
}

#[tauri::command]
fn forget_build(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    state.library.forget(&id)
}

/// Calculates `xml` and makes it the loaded build; `keep` adds it to the
/// kept builds.
async fn open_xml(state: &AppState, xml: String, keep: bool) -> CommandResult<Overview> {
    let cached = state.cached(&xml);
    let overview = match cached.overview {
        Some(overview) => overview,
        None => {
            let pool = pool(state)?;
            let calculated = xml.clone();
            let overview = blocking(move || Ok(analysis::overview(&pool, &calculated)?)).await?;
            state.remember(&xml, |c| c.overview = Some(overview.clone()));
            overview
        }
    };
    if keep {
        // Keeping is a convenience: a failure to keep does not stop the build.
        let _ = state.library.save(&xml, &overview.build);
    }
    *state.build.lock().map_err(|e| e.to_string())? = Some(xml);
    state.loads.fetch_add(1, Ordering::SeqCst);
    *state.gear.lock().map_err(|e| e.to_string())? = cached.gear;
    *state.results.lock().map_err(|e| e.to_string())? = Results {
        overview: Some(overview.clone()),
        ..Results::default()
    };
    Ok(overview)
}

#[tauri::command]
async fn diagnose(state: State<'_, AppState>) -> CommandResult<Diagnosis> {
    let load = state.loads.load(Ordering::SeqCst);
    let xml = build(&state)?;
    let diagnosis = match state.cached(&xml).diagnosis {
        Some(d) => d,
        None => {
            let (pool, calculated) = (pool(&state)?, xml.clone());
            let d = blocking(move || Ok(analysis::diagnose(&pool, &calculated)?)).await?;
            state.remember(&xml, |c| c.diagnosis = Some(d.clone()));
            d
        }
    };
    state.keep(load, |r| r.diagnosis = Some(diagnosis.clone()))?;
    Ok(diagnosis)
}

/// The coach's brief from the results so far; needs the diagnosis, and uses
/// the realistic numbers when they are in.
#[tauri::command]
fn coach(state: State<'_, AppState>) -> CommandResult<Brief> {
    let results = state.results.lock().map_err(|e| e.to_string())?;
    match (&results.overview, &results.diagnosis) {
        (Some(o), Some(d)) => Ok(analysis::brief(o, d, results.realistic.as_ref())),
        _ => Err("The diagnosis is not finished yet.".into()),
    }
}

/// The Build page: what to change, in order, each change measured by PoB.
/// Exchange prices are read for gem costs; without them the costs show no
/// price.
#[tauri::command]
async fn fixes(
    state: State<'_, AppState>,
    league: Option<String>,
) -> CommandResult<analysis::Fixes> {
    let xml = build(&state)?;
    if let Some(f) = state.cached(&xml).fixes {
        return Ok(f);
    }
    let (pool, calculated) = (pool(&state)?, xml.clone());
    let cache = state.data.root().join("market");
    let found = blocking(move || {
        let mut league = league.filter(|l| !l.trim().is_empty());
        let prices = match market::Live::new(market::Exchange::new(), Some(cache))
            .snapshot(league.as_deref())
        {
            Ok(s) => {
                // Gear search links go to the league the prices are from.
                league.get_or_insert(s.league);
                s.prices.into_iter().map(|(k, p)| (k, p.divines)).collect()
            }
            Err(_) => Default::default(),
        };
        let options = analysis::FixOptions {
            prices,
            league,
            tree: false,
        };
        Ok(analysis::fixes(&pool, &calculated, &options, &|_| {})?)
    })
    .await?;
    state.remember(&xml, |c| c.fixes = Some(found.clone()));
    Ok(found)
}

/// The build compared with up to 10 reference builds (PoB codes or build
/// links) of the same main skill and ascendancy, each difference measured
/// in the build.
#[tauri::command]
async fn transplant(
    state: State<'_, AppState>,
    references: Vec<String>,
    league: Option<String>,
) -> CommandResult<analysis::Transplant> {
    let (pool, xml) = (pool(&state)?, build(&state)?);
    let cache = state.data.root().join("market");
    blocking(move || {
        let mut refs = Vec::new();
        for (i, r) in references
            .iter()
            .map(|r| r.trim())
            .filter(|r| !r.is_empty())
            .enumerate()
        {
            let source = if r.starts_with("http://") || r.starts_with("https://") {
                r.to_owned()
            } else {
                format!("Build {}", i + 1)
            };
            let xml = pob::input::read_build(r)
                .map_err(|e| analysis::Error::Analysis(format!("{source}: {e}")))?;
            refs.push((source, xml));
        }
        let mut league = league.filter(|l| !l.trim().is_empty());
        let prices = match market::Live::new(market::Exchange::new(), Some(cache))
            .snapshot(league.as_deref())
        {
            Ok(s) => {
                league.get_or_insert(s.league);
                s.prices.into_iter().map(|(k, p)| (k, p.divines)).collect()
            }
            Err(_) => Default::default(),
        };
        let options = analysis::TransplantOptions { prices, league };
        Ok(analysis::transplant(&pool, &xml, &refs, &options, &|_| {})?)
    })
    .await
}

/// The passive tree swap for the Build page, added to its fixes. Slow (about
/// a minute), so the page asks for it after the rest.
#[tauri::command]
async fn tree_fix(state: State<'_, AppState>) -> CommandResult<analysis::Fixes> {
    let xml = build(&state)?;
    let Some(mut found) = state.cached(&xml).fixes else {
        return Err("The fixes are not worked out yet.".into());
    };
    if found.tree_searched {
        return Ok(found);
    }
    let (pool, calculated, base) = (pool(&state)?, xml.clone(), found.clone());
    let fix = blocking(move || Ok(analysis::fixes::tree_fix(&pool, &calculated, &base)?)).await?;
    analysis::fixes::add_tree(&mut found, fix);
    state.remember(&xml, |c| c.fixes = Some(found.clone()));
    Ok(found)
}

#[tauri::command]
async fn check_item(state: State<'_, AppState>, item: String) -> CommandResult<ItemCheck> {
    let (pool, xml) = (pool(&state)?, build(&state)?);
    blocking(move || Ok(analysis::item_check(&pool, &xml, &item)?)).await
}

#[tauri::command]
async fn gear(state: State<'_, AppState>) -> CommandResult<Gear> {
    let (pool, xml) = (pool(&state)?, build(&state)?);
    blocking(move || Ok(analysis::gear(&pool, &xml)?)).await
}

/// What each stat that can roll in `slot` is worth; measured once per build.
#[tauri::command]
async fn slot_values(state: State<'_, AppState>, slot: String) -> CommandResult<SlotValues> {
    if let Some(values) = state.gear.lock().map_err(|e| e.to_string())?.get(&slot) {
        return Ok(values.clone());
    }
    let load = state.loads.load(Ordering::SeqCst);
    let (pool, xml) = (pool(&state)?, build(&state)?);
    let (name, measured) = (slot.clone(), xml.clone());
    let values = blocking(move || Ok(analysis::slot_values(&pool, &measured, &name)?)).await?;
    state.remember(&xml, |c| {
        c.gear.insert(slot.clone(), values.clone());
    });
    if state.loads.load(Ordering::SeqCst) == load {
        state
            .gear
            .lock()
            .map_err(|e| e.to_string())?
            .insert(slot, values.clone());
    }
    Ok(values)
}

/// The trade search link for a measured slot.
#[tauri::command]
fn trade_link(
    state: State<'_, AppState>,
    slot: String,
    options: TradeOptions,
) -> CommandResult<String> {
    let gear = state.gear.lock().map_err(|e| e.to_string())?;
    let values = gear
        .get(&slot)
        .ok_or_else(|| format!("{slot} has not been measured yet."))?;
    analysis::trade_url(values, &options).map_err(|e| e.to_string())
}

/// Whether the app may open `url` in the browser: trade searches and the
/// sites the coaches cite (the AI coach searches only these), and
/// Anthropic's console for an API key. HTTPS only.
fn openable(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    assistant::tools::SITES
        .iter()
        .chain(&["platform.claude.com"])
        .any(|site| host == *site || host.strip_suffix(site).is_some_and(|h| h.ends_with('.')))
}

/// Opens a trade search or a cited page in the default browser.
#[tauri::command]
fn open_link(app: AppHandle, url: String) -> CommandResult<()> {
    use tauri_plugin_opener::OpenerExt;
    if !openable(&url) {
        return Err(
            "Only trade searches, cited pages and Anthropic's console can be opened.".into(),
        );
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("Could not open the browser: {e}"))
}

#[tauri::command]
async fn realistic(state: State<'_, AppState>, kept: Vec<String>) -> CommandResult<Realistic> {
    let load = state.loads.load(Ordering::SeqCst);
    let xml = build(&state)?;
    let cached = if kept.is_empty() {
        state.cached(&xml).realistic
    } else {
        None
    };
    let realistic = match cached {
        Some(r) => r,
        None => {
            let (pool, calculated, none_kept) = (pool(&state)?, xml.clone(), kept.is_empty());
            let r = blocking(move || Ok(analysis::realistic(&pool, &calculated, &kept)?)).await?;
            if none_kept {
                state.remember(&xml, |c| c.realistic = Some(r.clone()));
            }
            r
        }
    };
    state.keep(load, |r| r.realistic = Some(realistic.clone()))?;
    Ok(realistic)
}

/// Redoes every what-if the open build's diagnosis and realistic numbers
/// use from an edited build file, in fresh engines, and compares each number.
#[tauri::command]
async fn audit(state: State<'_, AppState>) -> CommandResult<analysis::Audit> {
    let xml = build(&state)?;
    let cached = state.cached(&xml);
    let pool = pool(&state)?;
    let install = pool.install().clone();
    blocking(move || {
        let diagnosis = match cached.diagnosis {
            Some(d) => d,
            None => analysis::diagnose(&pool, &xml)?,
        };
        let realistic = match cached.realistic {
            Some(r) => r,
            None => analysis::realistic(&pool, &xml, &[])?,
        };
        // Two engines of its own: the pool's are never used, so nothing a
        // what-if did can carry over, and memory stays modest.
        Ok(analysis::audit(
            &install,
            AUDIT_ENGINES,
            &xml,
            &diagnosis,
            &realistic,
        )?)
    })
    .await
}

#[tauri::command]
fn journal_report(state: State<'_, AppState>) -> CommandResult<journal::Report> {
    state.journal.report()
}

#[tauri::command]
fn journal_start(
    state: State<'_, AppState>,
    strategy: String,
    build: Option<String>,
    wealth: f64,
    tz_offset_minutes: i32,
) -> CommandResult<journal::Report> {
    state
        .journal
        .start(&strategy, build, wealth, tz_offset_minutes)?;
    state.journal.report()
}

#[tauri::command]
fn journal_pause(state: State<'_, AppState>, pause: bool) -> CommandResult<journal::Report> {
    state.journal.pause(pause)?;
    state.journal.report()
}

#[tauri::command]
fn journal_end(state: State<'_, AppState>, wealth: f64) -> CommandResult<journal::Report> {
    state.journal.end(wealth)?;
    state.journal.report()
}

#[tauri::command]
fn journal_discard(state: State<'_, AppState>) -> CommandResult<journal::Report> {
    state.journal.discard()?;
    state.journal.report()
}

#[tauri::command]
fn journal_forget_session(state: State<'_, AppState>, id: u64) -> CommandResult<journal::Report> {
    state.journal.forget_session(id)?;
    state.journal.report()
}

#[tauri::command]
fn journal_decide(
    state: State<'_, AppState>,
    kind: String,
    what: String,
    spent: f64,
    got: f64,
) -> CommandResult<journal::Report> {
    state.journal.decide(&kind, &what, spent, got)?;
    state.journal.report()
}

#[tauri::command]
fn journal_forget_decision(state: State<'_, AppState>, id: u64) -> CommandResult<journal::Report> {
    state.journal.forget_decision(id)?;
    state.journal.report()
}

#[tauri::command]
fn journal_set_log(
    state: State<'_, AppState>,
    path: Option<String>,
) -> CommandResult<journal::Report> {
    state.journal.set_log(path)?;
    state.journal.report()
}

/// Fresh engines the audit starts (each holds a PoB of its own).
const AUDIT_ENGINES: usize = 2;

#[tauri::command]
async fn plan(
    app: AppHandle,
    state: State<'_, AppState>,
    kept: Vec<String>,
    goal: Goal,
    steps: usize,
    max_loss: Option<f64>,
) -> CommandResult<Plan> {
    let (pool, xml) = (pool(&state)?, build(&state)?);
    let cancel = Arc::clone(&state.cancel);
    cancel.store(false, Ordering::SeqCst);
    let options = PlanOptions {
        kept,
        goal,
        steps: steps.clamp(1, 12),
        max_other_loss: max_loss.map(|v| v.max(0.0)),
        ..PlanOptions::default()
    };
    blocking(move || {
        let progress = |p: PlanProgress| {
            let _ = app.emit("plan-progress", p);
        };
        Ok(analysis::plan(&pool, &xml, &options, &progress, &|| {
            cancel.load(Ordering::SeqCst)
        })?)
    })
    .await
}

/// The market page: the league now (or `day` of a league, for planning),
/// against past leagues. Needs no build.
#[tauri::command]
async fn market(
    state: State<'_, AppState>,
    league: Option<String>,
    day: Option<usize>,
) -> CommandResult<market::View> {
    let cache = state.data.root().join("market");
    blocking(move || {
        let snapshot = match day {
            Some(_) => None,
            None => Some(
                market::Live::new(market::Exchange::new(), Some(cache))
                    .snapshot(league.as_deref())?,
            ),
        };
        Ok(market::view(market::Profile::bundled(), snapshot, day))
    })
    .await
}

/// Leagues trading on the exchange now, most active first.
#[tauri::command]
async fn market_leagues() -> CommandResult<Vec<market::live::ActiveLeague>> {
    blocking(|| Ok(market::Live::new(market::Exchange::new(), None).leagues()?)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoachModel {
    id: &'static str,
    name: &'static str,
    note: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AskStatus {
    /// Where the API key comes from, if there is one.
    key: Option<key::Source>,
    models: Vec<CoachModel>,
}

#[tauri::command]
fn ask_status() -> AskStatus {
    AskStatus {
        key: key::get().map(|(_, source)| source),
        models: assistant::price::MODELS
            .iter()
            .map(|&(id, name, note)| CoachModel { id, name, note })
            .collect(),
    }
}

#[tauri::command]
fn save_api_key(key: String) -> CommandResult<()> {
    key::save(&key)
}

#[tauri::command]
fn remove_api_key() -> CommandResult<()> {
    key::remove()
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", content = "text", rename_all = "camelCase")]
enum AskProgress {
    Text(String),
    Step(String),
}

/// The example build: a level 94 Snap Shaman from maxroll's Build of the
/// Week, which PoB 0.23.1 reproduces exactly.
const EXAMPLE: &str = include_str!("../../../fixtures/builds/maxroll_gd79010q.xml");

/// The conversation key for questions asked with no build open.
const NO_BUILD: u64 = u64::MAX;

/// Asks the AI coach. With a build open (`general` false) the conversation
/// starts from the build's PoB results (computing the diagnosis if it is not
/// in yet) and continues until another build is loaded or a new one is
/// started. With none, it answers from PoB's game data, the market and the
/// allowed sites, and cannot calculate a build.
#[tauri::command]
async fn ask(
    app: AppHandle,
    state: State<'_, AppState>,
    question: String,
    model: String,
    general: bool,
) -> CommandResult<Answer> {
    let question = question.trim().to_owned();
    if question.is_empty() {
        return Err("Type a question first.".into());
    }
    if !assistant::price::MODELS.iter().any(|(id, ..)| *id == model) {
        return Err(format!("Unknown model {model}."));
    }
    let (api_key, _) = key::get().ok_or("Add your Anthropic API key first.")?;
    let pool = pool(&state)?;
    let (load, xml, results) = if general {
        (NO_BUILD, EXAMPLE.to_owned(), None)
    } else {
        let r = state.results.lock().map_err(|e| e.to_string())?;
        let overview = r.overview.clone().ok_or("Load a build first.")?;
        (
            state.loads.load(Ordering::SeqCst),
            build(&state)?,
            Some((overview, r.diagnosis.clone(), r.realistic.clone())),
        )
    };
    let conversation = Arc::clone(&state.conversation);
    let market_cache = state.data.root().join("market");
    let stop = Arc::clone(&state.stop_answer);
    stop.store(false, Ordering::SeqCst);
    // For tests against a local server.
    let base = std::env::var("MIRRORBOUND_API_URL").ok();
    blocking(move || {
        let mut slot = conversation.lock().map_err(|e| e.to_string())?;
        let bench = Bench {
            pool: &pool,
            xml: &xml,
            market_cache: Some(&market_cache),
            player_build: results.is_some(),
        };
        if slot.as_ref().is_none_or(|(l, _)| *l != load) {
            let context = match results {
                None => assistant::general_context(bench),
                Some((overview, diagnosis, realistic)) => {
                    let diagnosis = match diagnosis {
                        Some(d) => d,
                        None => analysis::diagnose(&pool, &xml)?,
                    };
                    let brief = analysis::brief(&overview, &diagnosis, realistic.as_ref());
                    assistant::build_context(
                        bench,
                        &overview,
                        Some(&diagnosis),
                        Some(&brief),
                        realistic.as_ref(),
                    )?
                }
            };
            *slot = Some((load, Conversation::new(context)));
        }
        let (_, conversation) = slot.as_mut().expect("set above");
        let client = Client::new(&api_key, base.as_deref());
        let answer = conversation.ask(&client, &model, bench, &question, &stop, &mut |p| {
            let event = match p {
                Progress::Text(t) => AskProgress::Text(t),
                Progress::Step(s) => AskProgress::Step(s),
            };
            let _ = app.emit("ask-progress", event);
        })?;
        Ok(answer)
    })
    .await
}

#[tauri::command]
fn stop_answer(state: State<'_, AppState>) {
    state.stop_answer.store(true, Ordering::SeqCst);
}

/// Forgets the coach's conversation; the next question starts afresh. Waits
/// for an answer in progress to stop.
#[tauri::command]
async fn new_conversation(state: State<'_, AppState>) -> CommandResult<()> {
    state.stop_answer.store(true, Ordering::SeqCst);
    let conversation = Arc::clone(&state.conversation);
    blocking(move || {
        *conversation.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    commit: Option<&'static str>,
    /// Overlay hotkeys that could not be registered.
    hotkeys_taken: Vec<&'static str>,
}

#[tauri::command]
fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: update::version(),
        commit: update::commit(),
        hotkeys_taken: state
            .hotkeys_taken
            .lock()
            .map(|t| t.clone())
            .unwrap_or_default(),
    }
}

/// The newer release, if there is one.
#[tauri::command]
async fn check_update() -> CommandResult<Option<update::Release>> {
    tauri::async_runtime::spawn_blocking(update::check)
        .await
        .map_err(|e| e.to_string())?
}

/// Downloads and installs `release`, then restarts into it.
#[tauri::command]
async fn install_update(app: AppHandle, release: update::Release) -> CommandResult<()> {
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        update::install(&release, &|done, total| {
            let _ = emitter.emit("update-progress", (done, total));
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    // The new copy must not find this one still holding the one-copy lock.
    tauri_plugin_single_instance::destroy(&app);
    app.restart();
}

#[tauri::command]
fn cancel_plan(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// The warm engine pool, started on first use with one engine per core, at
/// most 4: each holds PoB's game data (roughly 300 MB), and the app runs
/// next to the game.
pub(crate) fn pool(state: &AppState) -> CommandResult<Arc<Pool>> {
    let mut slot = state.pool.lock().map_err(|e| e.to_string())?;
    if let Some(pool) = slot.as_ref() {
        return Ok(Arc::clone(pool));
    }
    let install = state
        .data
        .install(pob::PINNED_VERSION)
        .map_err(|e| e.to_string())?;
    let size = engines(std::thread::available_parallelism().map_or(4, |n| n.get()));
    let pool = Arc::new(Pool::new(&install, size).map_err(|e| e.to_string())?);
    *slot = Some(Arc::clone(&pool));
    Ok(pool)
}

/// PoB engines to run on a CPU with `threads` hardware threads: one per
/// thread up to 4, and 6 from 12 threads on. Each engine keeps a core busy
/// and holds about 500 MB, so more would cost memory for little.
fn engines(threads: usize) -> usize {
    if threads >= 12 {
        6
    } else {
        threads.clamp(1, 4)
    }
}

pub(crate) fn build(state: &AppState) -> CommandResult<String> {
    state
        .build
        .lock()
        .map_err(|e| e.to_string())?
        .clone()
        .ok_or_else(|| "No build loaded.".to_owned())
}

/// Runs PoB work off the UI thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Box<dyn std::error::Error + Send + Sync>> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || work().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

const TRAY: &str = "main";

/// Shows the main window and brings it to the front.
fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The icon in the taskbar's notification area: click to open, right-click
/// for the menu.
fn tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "open", "Open Mirrorbound", true, None::<&str>)?;
    let card = MenuItem::with_id(app, "card", "Show build card", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open, &card, &PredefinedMenuItem::separator(app)?, &quit],
    )?;
    let mut builder = TrayIconBuilder::with_id(TRAY)
        .tooltip("Mirrorbound")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "card" => {
                let _ = app.emit_to(overlay::LABEL, "overlay-toggle", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn route_view_of(state: &AppState) -> route::View {
    let world_areas = state
        .data
        .install(pob::PINNED_VERSION)
        .ok()
        .map(|i| i.src_dir().join("Data").join("WorldAreas.lua"));
    let mut view = state
        .routes
        .view(state.journal.log().as_deref(), world_areas.as_deref());
    let (next, back) = state.settings.route_keys();
    view.keys = [next, back];
    view
}

/// Moves the running route one step on or back, from a route key or a
/// mouse side button.
pub(crate) fn step_route(app: &AppHandle, next: bool) {
    let routes = &app.state::<AppState>().routes;
    let _ = if next { routes.next() } else { routes.back() };
    route_changed(app);
}

/// Tells both windows where the route run stands, and holds the route's
/// hotkeys only while a run is going.
fn route_changed(app: &AppHandle) {
    let state = app.state::<AppState>();
    let view = route_view_of(&state);
    let going = view.run.as_ref().is_some_and(|r| r.finished.is_none());
    overlay::route_hotkeys(app, going);
    let _ = app.emit("route", &view);
}

fn route_result(app: &AppHandle, done: Result<(), String>) -> CommandResult<route::View> {
    done?;
    route_changed(app);
    let state = app.state::<AppState>();
    Ok(route_view_of(&state))
}

#[tauri::command]
fn route_view(state: State<'_, AppState>) -> route::View {
    route_view_of(&state)
}

#[tauri::command]
fn route_start(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<route::View> {
    route_result(
        &app,
        state.routes.start(&id, state.journal.log().as_deref()),
    )
}

#[tauri::command]
fn route_stop(app: AppHandle, state: State<'_, AppState>) -> CommandResult<route::View> {
    route_result(&app, state.routes.stop())
}

#[tauri::command]
fn route_next(app: AppHandle, state: State<'_, AppState>) -> CommandResult<route::View> {
    route_result(&app, state.routes.next())
}

#[tauri::command]
fn route_back(app: AppHandle, state: State<'_, AppState>) -> CommandResult<route::View> {
    route_result(&app, state.routes.back())
}

#[tauri::command]
fn route_confirm(
    app: AppHandle,
    state: State<'_, AppState>,
    step: usize,
) -> CommandResult<route::View> {
    route_result(&app, state.routes.confirm(step))
}

#[tauri::command]
fn route_import(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> CommandResult<route::View> {
    route_result(&app, state.routes.import(&text).map(drop))
}

#[tauri::command]
fn route_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<route::View> {
    route_result(&app, state.routes.remove(&id))
}

#[tauri::command]
fn app_settings(state: State<'_, AppState>) -> settings::View {
    state.settings.view()
}

#[tauri::command]
fn set_close_to_tray(state: State<'_, AppState>, on: bool) -> CommandResult<settings::View> {
    state.settings.set_close_to_tray(on)?;
    Ok(state.settings.view())
}

/// Lets go of the route keys while one is being chosen, and takes them
/// back after.
#[tauri::command]
fn pause_route_keys(app: AppHandle, paused: bool) {
    overlay::ROUTE_KEYS_PAUSED.store(paused, std::sync::atomic::Ordering::SeqCst);
    std::thread::spawn(move || {
        route_changed(&app);
        mouse::choosing(&app, paused);
    });
}

#[tauri::command]
fn set_route_key(
    app: AppHandle,
    state: State<'_, AppState>,
    which: settings::RouteKey,
    key: String,
) -> CommandResult<settings::View> {
    state.settings.set_route_key(which, &key)?;
    // Hold the new key now if a run is going (and let go of the old one).
    // Off the window's thread: registering waits on the hotkey plugin.
    let handle = app.clone();
    std::thread::spawn(move || route_changed(&handle));
    Ok(state.settings.view())
}

#[tauri::command]
fn set_shortcut(
    state: State<'_, AppState>,
    kind: settings::Shortcut,
    on: bool,
) -> CommandResult<settings::View> {
    settings::set_shortcut(kind, on)?;
    Ok(state.settings.view())
}

/// The "add to the Start menu" offer was answered (yes or no): not asked
/// again.
#[tauri::command]
fn shortcuts_offered(state: State<'_, AppState>) -> CommandResult<settings::View> {
    state.settings.mark_offered()?;
    Ok(state.settings.view())
}

#[tauri::command]
fn open_data_folder(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(state.data.root().display().to_string(), None::<&str>)
        .map_err(|e| format!("Could not open the folder: {e}"))
}

/// The app's folders (WebView data, window position) are named after its
/// identifier; those from before the rename are moved to the new name once,
/// so settings carry over. Before any window opens.
fn move_folders_from_before_the_rename() {
    const OLD: &str = "app.builddoctor.desktop";
    const NEW: &str = "app.mirrorbound.desktop";
    for base in [dirs::data_local_dir(), dirs::data_dir(), dirs::config_dir()]
        .into_iter()
        .flatten()
    {
        let (old, new) = (base.join(OLD), base.join(NEW));
        if old.is_dir() && !new.exists() {
            let _ = std::fs::rename(old, new);
        }
    }
}

fn main() {
    move_folders_from_before_the_rename();
    update::clean_up();
    let data = match DataDir::new(None) {
        Ok(data) => data,
        Err(err) => {
            eprintln!("Mirrorbound cannot find a data folder: {err}");
            std::process::exit(1);
        }
    };
    // Run from the "Mirrorbound" folder for the first time: bring Path of
    // Building over from where the single-file app kept it.
    if data.is_portable() {
        data.adopt_platform_installs();
    }
    let error_log = data.root().join("startup-error.txt");
    tauri::Builder::default()
        .manage(AppState {
            library: library::Library::new(data.root()),
            icons: Arc::new(icons::Icons::new(data.root())),
            journal: Arc::new(journal::Journal::new(data.root())),
            settings: Arc::new(settings::Settings::new(data.root())),
            routes: Arc::new(route::Routes::new(data.root())),
            cache: Mutex::new(Vec::new()),
            overlay_on: AtomicBool::new(true),
            data,
            pool: Mutex::new(None),
            build: Mutex::new(None),
            gear: Mutex::new(HashMap::new()),
            results: Mutex::new(Results::default()),
            loads: AtomicU64::new(0),
            cancel: Arc::new(AtomicBool::new(false)),
            conversation: Arc::new(Mutex::new(None)),
            stop_answer: Arc::new(AtomicBool::new(false)),
            hotkeys_taken: Mutex::new(Vec::new()),
        })
        // Closing the main window either keeps the app in the tray (the
        // overlay keeps working, the tray icon shows it runs) or quits.
        // Never both hidden and running without the tray icon.
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. }
                    if window.state::<AppState>().settings.close_to_tray()
                        && window.app_handle().tray_by_id(TRAY).is_some() =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
                tauri::WindowEvent::Destroyed => window.app_handle().exit(0),
                _ => {}
            }
        })
        // One copy at a time: starting the app again shows the one running
        // (in the tray, say) instead of a second copy.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_opener::init())
        // The main window opens where it was last closed, at its size. The
        // overlay always goes to its own place. Whether it shows is decided
        // at start (not when the app was quit from the tray, window hidden).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&[overlay::LABEL, overlay::ROUTE_LABEL])
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        & !tauri_plugin_window_state::StateFlags::VISIBLE
                        & !tauri_plugin_window_state::StateFlags::DECORATIONS,
                )
                .build(),
        )
        .plugin(
            // The keys themselves are registered once the app runs (see
            // `overlay::register_hotkeys`), so a key another program holds
            // never stops the app from opening.
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    use tauri_plugin_global_shortcut::{Shortcut, ShortcutState};
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let is = |key: &str| {
                        key.parse::<Shortcut>()
                            .is_ok_and(|s| s.id() == shortcut.id())
                    };
                    if is(overlay::SEARCH_HOTKEY) {
                        let app = app.clone();
                        std::thread::spawn(move || overlay::copy_search(&app));
                    } else if let Some(next) = {
                        let (next, back) = app.state::<AppState>().settings.route_keys();
                        if is(&next) {
                            Some(true)
                        } else if is(&back) {
                            Some(false)
                        } else {
                            None
                        }
                    } {
                        // On a thread of its own: this handler runs while the
                        // hotkey plugin holds its lock, and route_changed
                        // registers or releases hotkeys (it would wait on
                        // itself forever).
                        let app = app.clone();
                        std::thread::spawn(move || step_route(&app, next));
                    } else {
                        let _ = app.emit_to(overlay::LABEL, "overlay-toggle", ());
                    }
                })
                .build(),
        )
        // The in-game overlay, and the clipboard it listens to.
        // Start Path of Building's engines while the home screen shows, so
        // the first build opens without their start-up.
        .setup(|app| {
            if let Err(err) = overlay::create(app.handle()) {
                eprintln!("The in-game overlay could not open: {err}");
            }
            overlay::watch_clipboard(app.handle().clone());
            overlay::register_hotkeys(app.handle().clone());
            if let Err(err) = tray(app.handle()) {
                eprintln!("The tray icon could not be made: {err}");
            }
            settings::refresh_shortcuts();
            // Started with Windows: stay in the tray until opened.
            if !std::env::args().any(|a| a == settings::IN_TRAY) {
                show_main(app.handle());
            }
            // The game log is read into a running session every few seconds,
            // so area times are right even while the window is hidden.
            // The game log is read every second: into a profit session, and
            // into a running route, which moves on as zones are entered.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let state = handle.state::<AppState>();
                loop {
                    state.journal.poll();
                    if state.routes.poll(state.journal.log().as_deref()) {
                        route_changed(&handle);
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            });
            // A run left going when the app closed carries on.
            route_changed(app.handle());
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let state = handle.state::<AppState>();
                if state.data.install(pob::PINNED_VERSION).is_ok() {
                    let _ = pool(&state);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_status,
            install_engine,
            load_build,
            open_saved,
            load_example,
            saved_builds,
            pob_builds,
            open_pob_build,
            pob_build_saved,
            item_icons,
            set_overlay,
            overlay_build,
            forget_build,
            diagnose,
            check_item,
            gear,
            slot_values,
            trade_link,
            open_link,
            coach,
            fixes,
            tree_fix,
            transplant,
            realistic,
            audit,
            journal_report,
            journal_start,
            journal_pause,
            journal_end,
            journal_discard,
            journal_forget_session,
            journal_decide,
            journal_forget_decision,
            journal_set_log,
            plan,
            cancel_plan,
            market,
            market_leagues,
            ask_status,
            save_api_key,
            remove_api_key,
            ask,
            stop_answer,
            new_conversation,
            app_info,
            app_settings,
            route_view,
            route_start,
            route_stop,
            route_next,
            route_back,
            route_import,
            route_confirm,
            set_route_key,
            pause_route_keys,
            route_remove,
            set_close_to_tray,
            set_shortcut,
            shortcuts_offered,
            open_data_folder,
            check_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            // The app has no console: the reason goes to a file in the data
            // folder, where it can be read.
            let message = format!("Mirrorbound could not start: {err}\n");
            eprint!("{message}");
            let _ = std::fs::write(&error_log, message);
            std::process::exit(1);
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn runs_more_engines_only_on_big_cpus() {
        assert_eq!(super::engines(2), 2);
        assert_eq!(super::engines(4), 4);
        assert_eq!(super::engines(8), 4);
        assert_eq!(super::engines(16), 6);
    }

    #[test]
    fn keys_builds_by_content() {
        assert_eq!(super::build_key("<a/>"), super::build_key("<a/>"));
        assert_ne!(super::build_key("<a/>"), super::build_key("<b/>"));
    }

    use super::openable;

    #[test]
    fn opens_only_the_allowed_sites() {
        for url in [
            "https://www.pathofexile.com/trade2/search/poe2/Standard?q=%7B%7D",
            "https://pathofexile.com/forum/view-thread/1",
            "https://www.poe2wiki.net/wiki/Resistance",
            "https://poe2db.tw/us/Snap",
            "https://maxroll.gg/poe2/build-guides/x",
            "https://mobalytics.gg/poe-2/guides/armour",
            "https://platform.claude.com/",
        ] {
            assert!(openable(url), "{url}");
        }
        for url in [
            "http://www.poe2wiki.net/wiki/Resistance",
            "https://evilpathofexile.com/",
            "https://poe2wiki.net.evil.com/",
            "https://example.com/?https://maxroll.gg/",
            "file:///C:/Windows",
        ] {
            assert!(!openable(url), "{url}");
        }
    }
}
