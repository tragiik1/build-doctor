// Mirrorbound interface. Every number shown comes from the Rust side, which
// gets it from Path of Building; this file only lays it out.

import { esc, fmt, pct, signed, pointChange, tone, sameSet, oneLine, duration, divines, parseAmount, clock, clockDelta, keyLabel, keyFromEvent, mouseKeyFromEvent } from "./lib/format.js";
import { morphChildren } from "./lib/morph.js";
import { markdown } from "./lib/markdown.js";
import { compareWithGame } from "./lib/compare.js";
import { icon } from "./lib/icons.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
// The window has no system title bar: the top bar is the title bar, with
// its own minimise, maximise and close.
const appWindow = window.__TAURI__.window.getCurrentWindow();

const state = {
  engine: null,          // { installed, pinned }
  busy: null,            // { title, detail, progress: 0..1 | null }
  error: null,
  maximized: false,      // the window fills the screen: the middle window button restores
  view: "brief",         // brief | ask | diagnosis | gear | item | plan | realistic | stats
  brief: null,           // { status: "running" | "done" | "error", result, error }
  fixes: null,           // { status: "running" | "done" | "error", result, error, tree: "running" | "done" | "error" }
  overview: null,
  diagnosis: null,       // { status: "running" | "done" | "error", result, error }
  itemText: "",
  itemCheck: null,
  transplant: { draft: "", status: null, result: null, error: null, count: 0 },  // Compared with top players
  gear: null,            // { slots, values: { [slot]: SlotValues }, selected, link, copied }
  trade: loadTrade(),    // { league, goal, maxPrice, currency, anyBase }
  loadSeq: 0,            // which load a running diagnosis belongs to
  kept: new Set(),       // condition vars the player keeps up
  realistic: null,
  realisticKept: null,   // kept set the realistic result was computed for
  goal: "damage",
  steps: 5,
  maxLoss: 0,            // % of the other side the plan may give up; null = any
  plan: null,
  campaign: { view: null, at: 0, draft: "", working: false },  // route::View and the route being written
  settings: null,          // settings::View: shortcuts, the tray, the data folder
  setup: { startMenu: true, desktop: false, startWithWindows: false },  // chosen on first setup
  audit: null,            // the maths check: { working } or { result } or { error }
  game: {},              // numbers typed from the in-game character panel, by PoB stat
  copied: false,
  app: null,             // { version, commit }
  update: null,          // { release, status: "available" | "installing" | "error", progress, error }
  saved: null,           // kept builds: [{ id, class, ascendancy, level, mainSkill, opened }]
  pob: null,             // Path of Building's folder: { dir, builds: [{ path, name, folder, class, ascendancy, level, modified }] }
  source: null,          // where the open build came from: { kind: "pob", path, name, saved } | { kind: "kept" } | { kind: "example" }
  savedAgain: false,     // the open PoB build was saved again since it was read
  changes: null,         // after a reload: { before: overview } to compare with

  homeFilter: "",
  palette: { open: false, q: "", at: 0 },  // the command bar (Ctrl+K)
  overlayOn: loadOverlayOn(),  // the in-game overlay checks copied items
  homeAll: false,        // list every build, not the first HOME_ROWS
  profit: {
    report: null,          // journal::Report
    fetched: 0,            // Date.now() when the report came in, for the live clock
    market: null,          // market::View, for the mirror price and the exalt rate
    error: null,
    working: false,
    strategy: "", div: "", ex: "", endDiv: "", endEx: "",
    kind: "craft", what: "", spent: "", got: "",
    logPath: "",
  },
  market: {
    mode: null,          // "now" | "start"
    league: "",          // "" = the most active challenge league
    leagues: null,       // [{ name, markets, challenge }]
    day: 2,              // day of a league, in "start" mode
    data: null,          // market::View
    loading: false,
    error: null,
    filter: "",
    sort: "traded",      // "traded" (what players hold first) | "change"
    all: false,          // show every rule, not the first 30 per side
  },
  ask: {
    status: null,        // { key: "saved" | "environment" | null, models: [{ id, name, note }] }
    model: loadModel(),
    draft: "",
    keyDraft: "",
    thread: [],          // [{ question, answer, error, live: { text, steps } | null }]
    working: false,
  },
};

// The app's mark: a gem with a plus.
const MARK = `<img class="mark" src="mark.png" alt="" aria-hidden="true">`;

// The loading indicator.
const SIGIL = `<span class="spinner" aria-hidden="true"></span>`;

// A panel saying what is being worked out, with the sigil.
function loader(title, detail, key = "loading") {
  return `<div class="panel loader" data-key="${key}">${SIGIL}<div class="phase"><strong>${esc(title)}</strong>${detail ? `<span class="muted">${esc(detail)}</span>` : ""}</div></div>`;
}

// Grey outlines of what is coming, shimmering.
function skeleton(rows) {
  return `<div class="panel skeleton" data-key="skeleton" aria-hidden="true">${Array.from({ length: rows }, (_, i) => `
    <div class="skel-row"><span class="skel skel-n"></span><span class="skel-lines"><span class="skel" style="width:${[46, 38, 52, 34][i % 4]}%"></span><span class="skel" style="width:${[78, 64, 86, 70][i % 4]}%"></span></span></div>`).join("")}</div>`;
}

// Item name colours as in game.
function rarityClass(rarity) {
  const r = String(rarity ?? "").toLowerCase();
  return ["normal", "magic", "rare", "unique"].includes(r) ? `rarity-${r}` : "";
}

// ---------------------------------------------------------------- helpers

function damage(plan, s) {
  return plan.usesFullDps ? s.fullDps : s.combinedDps + s.minionDps;
}

// Search settings survive restarts (per-viewer convenience only).
function loadTrade() {
  const defaults = { league: "", goal: "balanced", maxPrice: "", currency: "exalted", anyBase: false };
  try {
    return { ...defaults, ...JSON.parse(localStorage.getItem("trade") ?? "{}") };
  } catch {
    return defaults;
  }
}

function saveTrade() {
  try {
    localStorage.setItem("trade", JSON.stringify(state.trade));
  } catch {
    // Storage can be unavailable; the settings then last for this session.
  }
}

// ---------------------------------------------------------------- actions

function loadOverlayOn() {
  try { return localStorage.getItem("overlay") !== "off"; } catch { return true; }
}

function setOverlayOn(on) {
  state.overlayOn = on;
  try { localStorage.setItem("overlay", on ? "on" : "off"); } catch { /* the choice lasts this session */ }
  invoke("set_overlay", { on }).catch(() => {});
  render();
}

function loadModel() {
  try { return localStorage.getItem("coach-model") || "claude-opus-5-5"; } catch { return "claude-opus-5-5"; }
}

function saveModel() {
  try { localStorage.setItem("coach-model", state.ask.model); } catch { /* the choice lasts this session */ }
}

// Whether the work in progress was started on the page being shown.
const busyHere = () => state.busy && state.busy.view === state.view;

// Runs `task` as the one piece of work in progress, shown on the page that
// started it; other pages say it is running. Buttons that start work are
// disabled while it runs.
async function run(title, detail, task) {
  state.busy = { title, detail, progress: null, view: state.view };
  state.error = null;
  render();
  try {
    return await task();
  } catch (err) {
    state.error = String(err);
    return null;
  } finally {
    state.busy = null;
    render();
  }
}

async function checkForUpdate() {
  state.app = await invoke("app_info");
  render();
  try {
    const release = await invoke("check_update");
    if (release) state.update = { release, status: "available", progress: null };
  } catch {
    // Offline or GitHub unavailable: say nothing, try again next start.
  }
  render();
}

// "Check for updates" in Settings: says what it found, either way.
async function checkNow() {
  state.updateCheck = { status: "checking" };
  render();
  try {
    const release = await invoke("check_update");
    if (release) state.update = { release, status: "available", progress: null };
    state.updateCheck = { status: release ? "found" : "current", at: Date.now() };
  } catch (err) {
    state.updateCheck = { status: "error", error: String(err) };
  }
  render();
}

async function installUpdate() {
  state.update = { ...state.update, status: "installing", progress: 0, error: null };
  render();
  try {
    await invoke("install_update", { release: state.update.release });
  } catch (err) {
    state.update = { ...state.update, status: "error", error: String(err) };
    render();
  }
}

listen("update-progress", (event) => {
  const [done, total] = event.payload;
  if (state.update) state.update.progress = total ? done / total : null;
  render();
});

async function refreshEngine() {
  state.engine = await invoke("engine_status");
  render();
}

async function installEngine() {
  await run("Installing Path of Building", `Downloading PoB2 ${state.engine.pinned} from GitHub and checking every file. About 50 MB; this happens once.`, async () => {
    await invoke("install_engine");
    await refreshEngine();
  });
  await applySetupChoices();
}

// The shortcuts chosen on the setup step, made once Path of Building is in.
async function applySetupChoices() {
  if (!state.settings?.shortcutsSupported || !state.engine?.installed) return;
  for (const [kind, on] of Object.entries(state.setup)) {
    if (on) await invoke("set_shortcut", { kind, on: true }).catch(() => {});
  }
  state.settings = await invoke("shortcuts_offered").catch(() => state.settings);
  render();
}

async function loadBuild(input) {
  return openBuild("Reading the build", "Starting Path of Building and calculating it.", () => invoke("load_build", { input }), { kind: "kept" });
}

async function openSaved(id) {
  return openBuild("Opening the build", "Starting Path of Building and calculating it.", () => invoke("open_saved", { id }), { kind: "kept" });
}

async function openPob(path) {
  const b = state.pob?.builds.find((x) => x.path === path);
  const reload = state.source?.kind === "pob" && state.source.path === path && state.overview;
  const before = reload ? state.overview : null;
  const name = reload ? state.source.name : b?.name ?? path;
  const source = { kind: "pob", path, name, saved: 0 };
  await openBuild(reload ? "Reloading the build" : "Opening the build", `${name}, as last saved in Path of Building.`, async () => {
    const opened = await invoke("open_pob_build", { path });
    source.saved = opened.saved;
    return opened.overview;
  }, source);
  if (before && state.source === source) {
    state.changes = { before };
    render();
  }
}

// Whether the open build was saved again in Path of Building.
async function checkSavedAgain() {
  const src = state.source;
  if (src?.kind !== "pob" || state.busy || state.savedAgain) return;
  const saved = await invoke("pob_build_saved", { path: src.path }).catch(() => 0);
  if (state.source === src && saved > src.saved) {
    state.savedAgain = true;
    render();
  }
}

async function loadExample() {
  return openBuild("Opening the example", "A level 94 Snap Shaman from maxroll's Build of the Week.", () => invoke("load_example"), { kind: "example" });
}

// Makes the build the result of `task` (a load command) the open one.
async function openBuild(title, detail, task, source) {
  const overview = await run(title, detail, task);
  if (!overview) return;
  state.overview = overview;
  state.source = source;
  state.savedAgain = false;
  state.changes = null;
  state.ask.thread = [];
  runDiagnosis();
  state.kept = new Set();
  state.realistic = null;
  state.realisticKept = null;
  state.plan = null;
  state.itemCheck = null;
  state.gear = null;
  state.gearLoading = false;
  state.view = "brief";
  refreshSaved();
  render();
}

async function refreshSaved() {
  const [saved, pob] = await Promise.all([
    invoke("saved_builds").catch(() => []),
    invoke("pob_builds").catch(() => ({ dir: null, builds: [] })),
  ]);
  state.saved = saved;
  state.pob = pob;
  render();
}

async function forgetSaved(id) {
  await invoke("forget_build", { id }).catch((err) => { state.error = String(err); });
  await refreshSaved();
}

// Runs in the background after a build loads: the diagnosis, then the
// coach's brief from it, then the realistic numbers and the brief again with
// them. Results for a build loaded meanwhile are dropped.
async function runDiagnosis() {
  const seq = ++state.loadSeq;
  const current = () => seq === state.loadSeq;
  state.diagnosis = { status: "running" };
  state.brief = { status: "running" };
  state.fixes = { status: "running" };
  state.transplant = { ...state.transplant, status: null, result: null, error: null };
  // The Build page's fixes first: it is the page a build opens on.
  try {
    const result = await invoke("fixes", { league: state.trade.league.trim() || null });
    if (!current()) return;
    state.fixes = { status: "done", result, tree: "running" };
  } catch (err) {
    if (!current()) return;
    state.fixes = { status: "error", error: String(err) };
  }
  render();
  try {
    const result = await invoke("diagnose");
    if (!current()) return;
    state.diagnosis = { status: "done", result };
  } catch (err) {
    if (!current()) return;
    state.diagnosis = { status: "error", error: String(err) };
    state.brief = { status: "error", error: String(err) };
    render();
    return;
  }
  await refreshBrief(current);
  try {
    if (!state.realistic) {
      const realistic = await invoke("realistic", { kept: [] });
      if (!current()) return;
      if (!state.realistic) {
        state.realistic = realistic;
        state.realisticKept = new Set();
      }
    }
  } catch {
    // The brief stands without the realistic numbers.
  }
  if (current()) await refreshBrief(current);
  // The passive tree swap last: it is the slow search.
  if (current() && state.fixes?.status === "done") {
    try {
      const result = await invoke("tree_fix");
      if (current()) state.fixes = { status: "done", result, tree: "done" };
    } catch (err) {
      if (current()) state.fixes = { ...state.fixes, tree: "error", treeError: String(err) };
    }
    if (current()) render();
  }
}

async function refreshBrief(current) {
  try {
    const result = await invoke("coach");
    if (current()) state.brief = { status: "done", result, withRealistic: !!state.realistic };
  } catch (err) {
    if (current()) state.brief = { status: "error", error: String(err) };
  }
  if (current()) render();
}

// ---------------------------------------------------------------- market timing

// Reads the market for the current mode. The first visit reads the league
// now and, when it is past the days past leagues cover, opens the league
// start view instead.
async function loadMarket() {
  const m = state.market;
  if (m.loading) return;
  m.loading = true;
  m.error = null;
  render();
  try {
    if (!m.leagues) m.leagues = await invoke("market_leagues").catch(() => null);
    if (m.mode === "start") {
      m.data = await invoke("market", { day: m.day });
    } else {
      const data = await invoke("market", { league: m.league || null });
      if (m.mode === null && data.snapshot && data.snapshot.day > data.ruleDays) {
        m.mode = "start";
        m.now = data;
        m.data = await invoke("market", { day: m.day });
      } else {
        m.mode = "now";
        m.now = data;
        m.data = data;
      }
    }
  } catch (err) {
    m.error = String(err);
  } finally {
    m.loading = false;
    render();
  }
}

function setMarketMode(mode) {
  const m = state.market;
  m.mode = mode;
  m.all = false;
  if (mode === "now" && m.now) { m.data = m.now; render(); return; }
  loadMarket();
}

// ---------------------------------------------------------------- the AI coach

async function refreshAsk() {
  const status = await invoke("ask_status");
  state.ask.status = status;
  if (!status.models.some((m) => m.id === state.ask.model)) state.ask.model = status.models[0].id;
  render();
}

async function saveKey() {
  const key = document.getElementById("api-key")?.value.trim() ?? "";
  if (!key) return;
  try {
    await invoke("save_api_key", { key });
    state.ask.keyDraft = "";
    state.error = null;
  } catch (err) {
    state.error = String(err);
  }
  await refreshAsk();
}

async function removeKey() {
  try {
    await invoke("remove_api_key");
  } catch (err) {
    state.error = String(err);
  }
  await refreshAsk();
}

async function askQuestion(question) {
  const ask = state.ask;
  question = question.trim();
  if (!question || ask.working) return;
  const seq = state.loadSeq;
  const entry = { question, answer: null, error: null, live: { text: "", steps: [] } };
  ask.thread.push(entry);
  ask.draft = "";
  ask.working = true;
  render();
  scrollToEnd();
  try {
    const answer = await invoke("ask", { question, model: ask.model, general: !state.overview });
    if (seq === state.loadSeq) entry.answer = answer;
  } catch (err) {
    if (seq === state.loadSeq) entry.error = String(err);
  } finally {
    entry.live = null;
    ask.working = false;
    render();
    if (state.view === "ask") document.getElementById("ask-input")?.focus();
  }
}

async function newConversation() {
  state.ask.thread = [];
  state.ask.working = false;
  render();
  await invoke("new_conversation").catch(() => {});
}

function scrollToEnd() {
  const main = document.querySelector(".main");
  if (main) main.scrollTop = main.scrollHeight;
}

// Streamed text and steps go straight into the answer being written, so the
// question box keeps its focus and cursor.
function showLive() {
  const entry = state.ask.thread[state.ask.thread.length - 1];
  const box = document.getElementById("ask-live");
  if (!entry?.live || !box || state.view !== "ask") return;
  const main = document.querySelector(".main");
  const atEnd = main && main.scrollHeight - main.scrollTop - main.clientHeight < 80;
  const next = document.createElement("template");
  next.innerHTML = renderLive(entry.live);
  morphChildren(box, next.content);
  if (atEnd) scrollToEnd();
}

// Reads the worn items (instant) the first time the page opens. Not a
// `run`: it must not replace work in progress.
// Item art by item or base name: a data: URL, null when there is none, and
// missing while it is being looked up. Kept for the session.
const icons = {};

// The name an item's art goes by: a unique's own name, else its base type.
function iconName(s) {
  return String(s.rarity).toUpperCase() === "UNIQUE" ? s.item.split(", ")[0] : s.base;
}

async function loadIcons(names) {
  const wanted = [...new Set(names.filter((n) => n && !(n in icons)))];
  if (!wanted.length) return;
  const found = await invoke("item_icons", { names: wanted }).catch(() => ({}));
  for (const n of wanted) icons[n] = found[n] ?? null;
  render();
}

// The art in its frame. `keepFrame` keeps an empty frame where there is no
// art (the gear grid, so cards line up); elsewhere nothing is drawn.
function iconImg(name, keepFrame = true) {
  const src = icons[name];
  if (src === null && !keepFrame) return "";
  return `<span class="item-icon ${src === undefined ? "loading" : ""}">${src ? `<img src="${src}" alt="">` : ""}</span>`;
}

// The leagues trading on the Currency Exchange now, most active first: the
// same names the trade site uses.
async function loadLeagues() {
  if (state.market.leagues) return;
  state.market.leagues = await invoke("market_leagues").catch(() => null);
  render();
}

// The league a trade search uses when none is typed: the most active
// challenge league.
function defaultLeague() {
  return (state.market.leagues ?? []).find((l) => l.challenge)?.name ?? "";
}

async function openGear() {
  loadLeagues();
  if (state.gear || state.gearLoading) return;
  state.gearLoading = true;
  try {
    const result = await invoke("gear");
    state.gear = { slots: result.slots, values: {}, selected: null, copied: false, opened: false };
    loadIcons(result.slots.map(iconName));
  } catch (err) {
    state.error = String(err);
  } finally {
    state.gearLoading = false;
    render();
  }
}

async function measureSlot(slot) {
  state.gear.selected = slot;
  state.gear.copied = state.gear.opened = false;
  if (!state.gear.values[slot]) {
    const result = await run(`Measuring every stat for ${slot}`, "Path of Building puts each stat that can roll there on a blank item of your base and recalculates your build. About 10 to 30 seconds.", () => invoke("slot_values", { slot }));
    if (!result) { render(); return; }
    state.gear.values[slot] = result;
  }
  render();
}

function tradeOptions() {
  const t = state.trade;
  const max = parseAmount(t.maxPrice);
  return {
    league: t.league.trim() || defaultLeague(),
    goal: t.goal,
    maxPrice: Number.isFinite(max) && max > 0 ? max : null,
    currency: t.currency,
    anyBase: t.anyBase,
  };
}

async function tradeLink() {
  state.error = null;
  try {
    return await invoke("trade_link", { slot: state.gear.selected, options: tradeOptions() });
  } catch (err) {
    state.error = String(err);
    render();
    return null;
  }
}

async function openTrade() {
  const url = await tradeLink();
  if (!url) return;
  try {
    await invoke("open_link", { url });
    state.gear.opened = true;
    render();
  } catch (err) {
    state.error = String(err);
    render();
  }
}

async function copyTrade() {
  const url = await tradeLink();
  if (!url) return;
  await navigator.clipboard.writeText(url);
  state.gear.copied = true;
  render();
}

// Search settings changed: earlier confirmations no longer apply.
function tradeChanged() {
  saveTrade();
  if (state.gear) state.gear.copied = state.gear.opened = false;
}

async function checkItem() {
  const item = (document.getElementById("item-paste")?.value ?? "").trim();
  if (!item) return;
  state.itemText = item;
  state.itemCheck = null;
  const result = await run("Checking the item", "Path of Building equips it in each slot it fits and recalculates your build.", () => invoke("check_item", { item }));
  if (result) {
    state.itemCheck = result;
    loadIcons([checkedIconName(result)]);
  }
  render();
}

// "Name, Base" for named items: a unique's art goes by its name, others by base.
function checkedIconName(c) {
  const parts = c.item.split(", ");
  return String(c.rarity).toUpperCase() === "UNIQUE" ? parts[0] : parts[parts.length - 1];
}

// The maths check runs beside other work: it uses engines of its own.
async function runAudit() {
  const seq = state.loadSeq;
  state.audit = { working: true };
  render();
  try {
    const result = await invoke("audit");
    if (seq === state.loadSeq) state.audit = { result };
  } catch (err) {
    if (seq === state.loadSeq) state.audit = { error: String(err) };
  }
  render();
}

async function runRealistic() {
  const kept = [...state.kept];
  const result = await run("Testing each condition", "Path of Building recalculates the build with every assumed condition switched off, one at a time.", () => invoke("realistic", { kept }));
  if (!result) return;
  state.realistic = result;
  state.realisticKept = new Set(kept);
  render();
}

async function runPlan() {
  state.plan = null;
  const result = await run("Building your passive tree plan", "", () => invoke("plan", { kept: [...state.kept], goal: state.goal, steps: state.steps, maxLoss: state.maxLoss }));
  if (result) state.plan = result;
  render();
}

function resetBuild() {
  state.loadSeq++;
  state.ask.thread = [];
  state.ask.working = false;
  invoke("new_conversation").catch(() => {});
  state.overview = null;
  state.source = null;
  state.savedAgain = false;
  state.changes = null;
  state.diagnosis = null;
  state.brief = null;
  state.fixes = null;
  state.realistic = null;
  state.plan = null;
  state.game = {};
  state.audit = null;
  state.error = null;
  state.view = "brief";
  refreshSaved();
  render();
}

// An item copied in game: its check, from the overlay's run, fills Check an
// item here as well.
let latestCopy = 0;
listen("overlay-item", (event) => {
  const it = event.payload;
  // A slower check of an earlier copy never replaces the latest one.
  if (it.copy < latestCopy) return;
  latestCopy = it.copy;
  if (it.status === "checking") state.itemText = it.text.replace(/\r\n/g, "\n").trim();
  if (it.status === "done") {
    state.itemCheck = it.check;
    loadIcons([checkedIconName(it.check)]);
  }
  if (state.view === "item") render();
});

listen("install-progress", (event) => {
  const p = event.payload;
  if (!state.busy) return;
  state.busy.detail = `${p.done.toLocaleString("en-US")} of ${p.total.toLocaleString("en-US")} files · ${(p.bytes / 1e6).toFixed(1)} MB, each checked against Path of Building's own list`;
  state.busy.progress = p.total ? p.done / p.total : null;
  render();
});

listen("plan-progress", (event) => {
  if (state.busy) {
    const p = event.payload;
    state.busy.detail = `Step ${p.step} of ${p.steps}: ${p.phase}`;
    state.busy.progress = Math.min(1, (p.step - 1 + phaseShare(p.phase)) / p.steps);
    render();
  }
});

listen("ask-progress", (event) => {
  const entry = state.ask.thread[state.ask.thread.length - 1];
  if (!entry?.live) return;
  const p = event.payload;
  if (p.kind === "text") entry.live.text += p.text;
  else entry.live.steps.push(p.text);
  showLive();
});

function phaseShare(phase) {
  if (phase.startsWith("Screening every")) return 0.1;
  if (phase.startsWith("Screening the best")) return 0.6;
  if (phase.startsWith("Trying")) return 0.7;
  if (phase.startsWith("Reloading")) return 0.95;
  return 0;
}

// ---------------------------------------------------------------- views

function render() {
  const root = document.getElementById("app");
  const view = currentView();
  const html = `<div class="shell" data-key="shell">${renderTop()}${renderRail()}<main class="main"><div class="page ${view === "home" ? "home-page" : ""}" data-key="${esc(view)}-${state.loadSeq}">${view === "home" ? renderStart() : renderView()}</div></main>${renderPalette()}</div>`;
  const next = document.createElement("template");
  next.innerHTML = html;
  morphChildren(root, next.content);
  followRunStep();
  if (state.palette.open) document.getElementById("palette-q")?.focus();
}

// How long ago a unix time was, in words.
function ago(seconds) {
  const s = Date.now() / 1000 - seconds;
  if (s < 90) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  const d = Math.floor(s / 86400);
  return d === 1 ? "yesterday" : `${d} days ago`;
}

function buildName(b) {
  return b.ascendancy ?? b.class;
}

// Rows on the home screen before "Show all".
const HOME_ROWS = 8;

// Every build the player has, newest first: the ones saved in Path of
// Building's folder and the ones opened from a code.
function homeBuilds() {
  const pob = (state.pob?.builds ?? []).map((b) => ({
    key: "pob:" + b.path,
    open: `data-pob="${esc(b.path)}"`,
    name: b.name,
    detail: [b.ascendancy ?? b.class, b.level != null ? `level ${b.level}` : null, b.folder].filter(Boolean).join(" · "),
    when: b.modified,
    whenLabel: "Saved",
    search: [b.name, b.class, b.ascendancy, b.folder].join(" ").toLowerCase(),
  }));
  const kept = (state.saved ?? []).map((b) => ({
    key: "kept:" + b.id,
    open: `data-saved="${esc(b.id)}"`,
    forget: b.id,
    name: buildName(b),
    detail: [b.ascendancy ? b.class : null, b.level != null ? `level ${b.level}` : null, b.mainSkill, "from a code"].filter(Boolean).join(" · "),
    when: b.opened,
    whenLabel: "Opened",
    search: [b.class, b.ascendancy, b.mainSkill].join(" ").toLowerCase(),
  }));
  return [...pob, ...kept].sort((a, b) => b.when - a.when);
}

// The home screen: the player's builds (from Path of Building's folder, and
// any opened from a code), other ways to open one, and the market, which
// needs no build.
function renderStart() {
  const e = state.engine;
  const ready = !!(e && e.installed);
  const busy = !!state.busy;
  const off = busy || !ready ? 'aria-disabled="true"' : "";
  const all = homeBuilds();
  const query = state.homeFilter.trim().toLowerCase();
  const matching = query ? all.filter((b) => b.search.includes(query) || b.name.toLowerCase().includes(query)) : all;
  const shown = state.homeAll || query ? matching : matching.slice(0, HOME_ROWS);
  const found = state.pob?.dir;
  const rows = shown.map((b) => `
        <div class="saved-row">
          <button class="saved-open" ${b.open} ${off}>
            <span class="saved-text">
              <span class="saved-name">${esc(b.name)}</span>
              <span class="muted saved-detail">${esc(b.detail)}</span>
            </span>
            <span class="faint saved-when">${b.whenLabel} ${ago(b.when)}</span>
          </button>
          ${b.forget ? `<button class="saved-forget" data-forget="${esc(b.forget)}" title="Remove from this list" ${busy ? 'aria-disabled="true"' : ""}>Remove</button>` : ""}
        </div>`).join("");
  const list = all.length ? `
    <section class="home-section">
      <div class="home-section-head">
        <h2>Your builds</h2>
        ${all.length > HOME_ROWS ? `<input class="home-filter" id="home-filter" type="search" placeholder="Find a build" value="${esc(state.homeFilter)}" spellcheck="false">` : ""}
      </div>
      <div class="saved">${rows || `<p class="saved-none muted">No build matches “${esc(state.homeFilter)}”.</p>`}</div>
      ${!query && !state.homeAll && matching.length > HOME_ROWS ? `<button class="link home-more" data-action="home-all">Show all ${matching.length}</button>` : ""}
    </section>` : `
    <section class="home-section">
      <h2>Your builds</h2>
      <div class="home-empty">
        <p>${found ? "No builds saved in Path of Building yet" : "Path of Building (PoE2) not found in Documents"}</p>
        <p class="muted">Builds you save there show up here.</p>
        <div class="home-actions">
          <button class="btn" data-action="example" ${off}>Open an example build</button>
        </div>
      </div>
    </section>`;
  const code = `
    <section class="home-section">
      <h2>Open from a code or link</h2>
      <div class="paste-row">
        <input class="paste" id="paste" type="text" spellcheck="false" autocomplete="off" placeholder="Path of Building code, or a pobb.in, poe.ninja, maxroll or poe2db link" value="${esc(state.pasteDraft ?? "")}" ${busy || !ready ? "disabled" : ""}>
        <button class="btn primary" data-action="load" ${off}>Open</button>
      </div>
      <details class="where-from">
        <summary>Where to find one</summary>
        <ul>
          <li><strong>Path of Building:</strong> Import/Export Build, Generate, Copy.</li>
          <li><strong>Your character on poe.ninja:</strong> open it and copy its Path of Building export.</li>
          <li><strong>A guide on maxroll, pobb.in or poe2db:</strong> copy the link to its Path of Building build.</li>
        </ul>
        <p class="faint">Ctrl+V anywhere on this screen opens a copied code or link.</p>
      </details>
      ${all.length ? `<p class="home-example"><button class="link" data-action="example" ${off}>Open an example build</button></p>` : ""}
    </section>`;
  const setup = `
    <section class="home-section home-setup">
      <p class="muted">Path of Building ${esc(e?.pinned ?? "")} · about 50 MB · kept apart from your own copy</p>
      ${state.settings?.shortcutsSupported ? `<div class="setup-choices">
        ${setupChoice("startMenu", "Add to the Start menu")}
        ${setupChoice("desktop", "Add a desktop shortcut")}
        ${setupChoice("startWithWindows", "Start with Windows, in the tray")}
      </div>` : ""}
      <div class="home-actions">
        <button class="btn primary" data-action="install" ${busy || !e ? 'aria-disabled="true"' : ""}>Install Path of Building ${esc(e?.pinned ?? "")}</button>
      </div>
    </section>`;
  const tools = TOOLS().filter(([id]) => id !== "overlay" && (ready || id !== "ask"));
  const market = `
    <section class="home-section">
      <h2>Tools</h2>
      <div class="home-tools">
        ${tools.map(([id, label, note]) => `<button class="home-tool" data-view="${id}">${icon(id)}<span>${label}</span>${note ? `<small>${esc(note)}</small>` : ""}</button>`).join("")}
      </div>
    </section>`;
  return `
    <div class="page-head"><h1>${ready ? "Builds" : "Set up"}</h1></div>
    ${ready && shortcutOffer() ? `<div class="offer">
      <strong>Add Mirrorbound to the Start menu?</strong>
      <span class="offer-actions"><button class="btn small primary" data-action="offer-add">Add</button><button class="btn small ghost" data-action="offer-skip">Not now</button></span>
    </div>` : ""}
    ${state.profit.report?.active ? `<button class="banner" data-view="profit">${icon("profit")}<span><strong>${esc(state.profit.report.active.strategy)}</strong><span class="muted">Session running · ${profitNote()}</span></span><span class="banner-go">Open</span></button>` : ""}
    ${busy ? renderBusy() : ""}
    ${state.error ? `<div class="error">${esc(state.error)}</div>` : ""}
    ${ready ? list + code : setup}
    ${market}`;
}

function renderBusy() {
  const b = state.busy;
  const determinate = b.progress != null;
  return `
    <div class="panel progress ${determinate ? "" : "loader"}" data-key="busy">
      ${determinate ? "" : SIGIL}
      <div class="phase"><strong>${esc(b.title)}</strong><span class="muted">${esc(b.detail)}</span></div>
      ${determinate ? `<div class="track"><i style="width:${(b.progress * 100).toFixed(1)}%"></i></div>` : ""}
    </div>`;
}

// The pages, in the rail's order: the build's (shown while one is open),
// then the tools. Ctrl+1 to Ctrl+9 go to them top to bottom.
const BUILD_PAGES = [["brief", "Build"], ["diagnosis", "Diagnosis"], ["gear", "Gear"], ["item", "Items"], ["plan", "Tree"], ["realistic", "Conditions"], ["stats", "Stats"]];
const TOOL_PAGES = [["profit", "Profit"], ["campaign", "Campaign"], ["ask", "Assistant"], ["market", "Market"], ["overlay", "Overlay"]];
const PAGES = Object.fromEntries([["home", "Builds"], ...BUILD_PAGES, ...TOOL_PAGES, ["settings", "Settings"]]);
const TOOLS = () => TOOL_PAGES.map(([id, label]) => [id, label, pageNote(id)]);

// The open view, with no build open counting the build's pages as Builds.
function currentView() {
  if (!state.overview && (state.view === "home" || BUILD_PAGES.some(([id]) => id === state.view))) return "home";
  return state.view;
}

// What a page's rail button says besides its name: a count, or that
// something runs there.
function pageNote(id) {
  const o = state.overview;
  if (id === "diagnosis" && state.diagnosis?.status === "done") {
    const n = state.diagnosis.result.findings.filter((f) => f.severity !== "note").length;
    return n ? `${n} ${n === 1 ? "finding" : "findings"}` : "";
  }
  if (id === "plan" && state.plan) return `${state.plan.steps.length} steps`;
  if (id === "realistic" && o) {
    const n = o.assumptions.filter((a) => a.kind === "condition").length;
    return n ? `${n} assumed` : "";
  }
  if (id === "profit") return profitNote();
  if (id === "campaign") return campaignNote();
  if (id === "ask" && state.ask.working) return "answering";
  if (id === "overlay" && !state.overlayOn) return "off";
  return "";
}

function railButton(id, label, key) {
  const note = pageNote(id);
  const live = (id === "profit" && state.profit.report?.active) || (id === "campaign" && note) || (id === "ask" && state.ask.working);
  const title = [note, key ? `Ctrl+${key}` : ""].filter(Boolean).join(" · ");
  return `<button class="rail-btn ${currentView() === id ? "on" : ""} ${id === "overlay" && !state.overlayOn ? "dim" : ""}" data-view="${id}" ${title ? `data-tip="${esc(title)}"` : ""}>${icon(id)}<span>${esc(label)}</span>${live ? `<i class="rail-dot"></i>` : ""}</button>`;
}

function renderRail() {
  const pages = state.overview ? BUILD_PAGES : [];
  let key = 0;
  const buttons = (list) => list.map(([id, label]) => railButton(id, label, ++key <= 9 ? key : 0)).join("");
  return `
    <nav class="rail" aria-label="Pages">
      <button class="rail-btn ${currentView() === "home" ? "on" : ""}" data-view="home">${icon("home")}<span>Builds</span></button>
      ${pages.length ? `<hr>${buttons(pages)}` : ""}
      <hr>
      ${buttons(TOOL_PAGES)}
      <button class="rail-btn end ${state.view === "settings" ? "on" : ""}" data-view="settings" data-tip="Ctrl+,">${icon("settings")}<span>Settings</span></button>
    </nav>`;
}

// ---------------------------------------------------------------- command bar

function openPalette(open) {
  state.palette = { open, q: "", at: 0 };
  render();
}

// Everything the command bar can do: pages, builds to open, actions. Each
// item is a button carrying the same data attributes as the rest of the app,
// so a click does exactly what that button does elsewhere.
function paletteItems() {
  const ready = !!state.engine?.installed;
  const items = [];
  const page = (id, label, hint = "") => items.push({ group: "Pages", icon: id === "home" ? "home" : id, label, hint, attr: `data-view="${id}"` });
  page("home", "Builds");
  if (state.overview) for (const [id, label] of BUILD_PAGES) page(id, label, pageNote(id));
  for (const [id, label] of TOOL_PAGES) page(id, label, pageNote(id));
  page("settings", "Settings");
  if (ready) {
    for (const b of homeBuilds()) items.push({ group: "Builds", icon: "brief", label: b.name, hint: b.detail, attr: b.open, search: b.search });
  }
  const action = (label, attr, ico, hint = "") => items.push({ group: "Actions", icon: ico, label, hint, attr });
  if (state.overview && state.source?.kind === "pob") action("Reload build", `data-action="reload"`, "reload", "from Path of Building");
  if (state.overview) action("Close build", `data-action="reset"`, "close");
  if (ready) action("Open the example build", `data-action="example"`, "book");
  action("Check for updates", `data-action="check-update"`, "reload");
  action("Open the data folder", `data-action="open-data"`, "folder");
  const q = state.palette.q.trim().toLowerCase();
  if (!q) return items.filter((i) => i.group !== "Builds" || items.indexOf(i) < items.findIndex((x) => x.group === "Builds") + 5);
  const words = q.split(/\s+/);
  return items.filter((i) => {
    const text = `${i.label} ${i.hint} ${i.search ?? ""}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

function renderPalette() {
  if (!state.palette.open) return "";
  const items = paletteItems();
  const at = Math.min(state.palette.at, Math.max(items.length - 1, 0));
  let group = null;
  const rows = items.map((it, i) => {
    const head = it.group !== group ? `<div class="pal-group">${(group = it.group)}</div>` : "";
    return `${head}<button class="pal-item ${i === at ? "on" : ""}" ${it.attr} data-at="${i}">${icon(it.icon)}<span class="pal-label">${esc(it.label)}</span>${it.hint ? `<span class="pal-hint">${esc(it.hint)}</span>` : ""}${i === at ? `<kbd>Enter</kbd>` : ""}</button>`;
  }).join("");
  return `
    <div class="palette-dim" data-action="palette-close" data-key="palette-dim"></div>
    <div class="palette" role="dialog" aria-label="Search or jump to" data-key="palette">
      <label class="pal-q">${icon("search")}<input id="palette-q" type="text" placeholder="Search pages, builds and actions" value="${esc(state.palette.q)}" spellcheck="false" autocomplete="off"><kbd>Esc</kbd></label>
      <div class="pal-list">${rows || `<div class="pal-none">Nothing matches “${esc(state.palette.q)}”</div>`}</div>
    </div>`;
}

// The top bar: the mark, where you are, the command bar and updates.
function renderTop() {
  const b = state.overview?.build;
  const view = currentView();
  const u = state.update;
  const update = !u ? ""
    : u.status === "installing" ? `<span class="top-note">Updating to ${esc(u.release.version)}${u.progress != null ? ` · ${Math.round(u.progress * 100)}%` : ""}</span>`
    : u.status === "error" ? `<button class="btn small" data-action="update" title="${esc(u.error)}">${icon("reload")}Update failed, retry</button>`
    : `<button class="btn small primary" data-action="update">${icon("reload")}Update to ${esc(u.release.version)}</button>`;
  return `
    <header class="top" data-tauri-drag-region>
      <div class="top-start" data-tauri-drag-region>
      <button class="brand" data-view="home" aria-label="Builds">${MARK}<span class="brand-word">Mirrorbound</span></button>
      <span class="crumbs" data-tauri-drag-region>
        ${b ? `<button class="crumb" data-view="home" data-tip="Switch build" data-tip-side="below">${esc(b.ascendancy ?? b.class)}${b.level != null ? `<span class="faint">level ${esc(b.level)}</span>` : ""}</button>` : ""}
        ${b && state.source?.kind === "pob" ? `<button class="icon-btn small" data-action="reload" data-tip="Reload from Path of Building" data-tip-side="below" aria-label="Reload" ${state.busy ? 'aria-disabled="true"' : ""}>${icon("reload")}</button>` : ""}
        ${b ? `<span class="sep">/</span>` : ""}<span class="crumb-page">${esc(PAGES[view] ?? "")}</span>
      </span>
      </div>
      <button class="search" data-action="palette" aria-label="Search or jump to">${icon("search")}<span>Search or jump to</span><kbd>Ctrl K</kbd></button>
      <span class="top-end" data-tauri-drag-region>${update}<span class="win-controls">
        <button class="win-btn" data-win="minimize" aria-label="Minimise">${icon("minimize")}</button>
        <button class="win-btn" data-win="maximize" aria-label="${state.maximized ? "Restore" : "Maximise"}">${icon(state.maximized ? "restore" : "maximize")}</button>
        <button class="win-btn close" data-win="close" aria-label="Close">${icon("close")}</button>
      </span></span>
    </header>`;
}

function renderView() {
  const here = !state.busy || state.busy.view === state.view;
  const busy = state.busy && here ? renderBusy() : "";
  const elsewhere = state.busy && !here
    ? `<div class="verdict"><strong>Working</strong><span class="muted">${esc(state.busy.title)} on ${esc(PAGES[state.busy.view])}. You can keep reading; new work starts when it is done.</span></div>`
    : "";
  const error = state.error ? `<div class="error">${esc(state.error)}</div>` : "";
  const again = state.savedAgain && state.overview
    ? `<div class="verdict saved-again"><strong>Saved again in Path of Building</strong><span class="muted">These pages show the build as it was when opened.</span><button class="btn small primary" data-action="reload" ${state.busy ? 'aria-disabled="true"' : ""}>Reload</button></div>`
    : "";
  return again + pageView(elsewhere, busy, error);
}

function pageView(elsewhere, busy, error) {
  if (state.view === "realistic") return elsewhere + renderRealistic() + busy + error;
  if (state.view === "plan") return elsewhere + renderPlan() + error;
  if (state.view === "item") return elsewhere + renderItem() + error;
  if (state.view === "gear") return elsewhere + renderGear() + error;
  if (state.view === "stats") return elsewhere + renderStats() + error;
  if (state.view === "brief") return elsewhere + renderBrief() + error;
  if (state.view === "ask") return elsewhere + renderAsk() + error;
  if (state.view === "market") return elsewhere + renderMarket() + error;
  if (state.view === "profit") return elsewhere + renderProfit() + error;
  if (state.view === "settings") return elsewhere + renderSettings() + error;
  if (state.view === "campaign") return elsewhere + renderCampaign() + error;
  if (state.view === "overlay") return elsewhere + renderOverlay() + error;
  return elsewhere + renderDiagnosisPage() + error;
}

function stat(group, name) {
  for (const g of state.overview.groups) for (const r of g.rows) if (r.stat === name) return r.value;
  return null;
}

// The Build page: what to change on the character, in what order, and what
// each change gives, every number measured by Path of Building.

const FIXES_SHOWN = 5;

function costText(c) {
  const price = c.divines != null ? `, about ${fmt(c.divines)} div each on the exchange` : ", no exchange price";
  switch (c.tag) {
    case "free": return c.item ? `Free: ${esc(c.item)}` : "Free: a gem you have, or a skill switched off";
    case "gold": return "Gold, for the passive respec";
    case "currency": return `${esc(c.item ?? "Currency")}${price}`;
    case "trade": return `Trade site${c.item ? `: a ${esc(c.item)} with the new mod` : ""} (not priced)`;
    default: return "Farmed or crafted (not priced)";
  }
}

function gainText(f, label) {
  const parts = [];
  if (Math.abs(f.damagePct) >= 0.05) parts.push(`<span class="${tone(f.damagePct)}">${signed(f.damagePct)}</span> main skill ${esc(label)}`);
  if (Math.abs(f.defencePct) >= 0.05) parts.push(`<span class="${tone(f.defencePct)}">${signed(f.defencePct)}</span> defence`);
  return parts.length ? parts.join(", ") : "No change in damage or defence";
}

// PoB's numbers before and after, each with a few words on what it is.
function workingTable(f, label) {
  const w = f.working;
  const damage = (s) => label === "DPS" ? s.combinedDps + s.minionDps : s.hitDps;
  const rows = [
    [`Main skill ${label}`, "damage per second of the build's main skill", damage(w.before), damage(w.after)],
    ["Total EHP", "how much damage it takes to kill you, counting life, energy shield and mitigation", w.before.ehp, w.after.ehp],
    ["Smallest max hit", "the biggest single hit you survive, of the damage type you are weakest to", w.before.minHit, w.after.minHit],
  ];
  return `<table class="data working-table">
    <tr><th></th><th class="num">Before</th><th class="num">After</th><th class="num"></th></tr>
    ${rows.map(([name, what, a, b]) => `<tr><td>${name} <span class="faint">(${what})</span></td><td class="num">${fmt(a)}</td><td class="num">${fmt(b)}</td><td class="num"><span class="${tone(pct(a, b))}">${signed(pct(a, b))}</span></td></tr>`).join("")}
  </table>`;
}

function renderFix(f, i, r) {
  const facts = [
    ["Where", esc(f.place)],
    f.count != null ? ["Builds with it", `${f.count} of ${r.references.length}`] : null,
    f.needsLevel ? ["Needs", `Level ${f.needsLevel}`] : null,
    f.resolves ? ["Fixes", esc(f.resolves)] : null,
    ["You get", gainText(f, r.damageLabel)],
    ["Costs", costText(f.cost)],
    f.lose ? ["You give up", esc(f.lose)] : null,
  ].filter(Boolean);
  const choices = f.choices?.length ? `<table class="data choices-table">
      <tr><th>Persistent skill</th><th class="num">Spirit freed</th><th class="num">Damage</th><th class="num">Defence</th></tr>
      ${f.choices.map((c) => `<tr><td>${esc(c.skill)}</td><td class="num">${fmt(c.spirit)}</td><td class="num"><span class="${tone(c.damagePct)}">${signed(c.damagePct)}</span></td><td class="num"><span class="${tone(c.defencePct)}">${signed(c.defencePct)}</span></td></tr>`).join("")}
    </table>` : "";
  const assumed = f.working.assumed.length
    ? `<p class="faint">Measured with ${f.working.assumed.length} combat condition${f.working.assumed.length === 1 ? "" : "s"} set in Path of Building: ${esc(f.working.assumed.join("; "))}.</p>`
    : `<p class="faint">No combat conditions set in Path of Building.</p>`;
  return `<li class="plan-step fix">
    <div class="step-n">${i + 1}</div>
    <div class="step-body">
      <h3>${esc(f.action)}</h3>
      <dl class="fix-facts">${facts.map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join("")}</dl>
      ${f.caution ? `<p class="fix-flag">${esc(f.caution)}</p>` : ""}
      ${f.depends ? `<p class="fix-flag">${esc(f.depends)}</p>` : ""}
      ${f.also?.length ? `<p class="faint fix-also">The same gain on: ${esc(f.also.join(", "))}.</p>` : ""}
      ${choices}
      <div class="step-actions">
        <details class="step-why"><summary>Show the working</summary>
          <p><span class="faint">Change:</span> ${esc(f.working.change)}</p>
          ${workingTable(f, r.damageLabel)}
          <p class="faint">Path of Building ${esc(f.working.pobVersion)}, full calculation on a copy of your build.</p>
          ${assumed}
        </details>
        ${f.tradeUrl ? `<button class="link step-source" data-open="${esc(f.tradeUrl)}">Search the trade site</button>` : ""}
      </div>
    </div>
  </li>`;
}

function renderBrief() {
  const head = `
    <div class="page-head"><div>
      <h1>Build</h1>
    </div></div>`;
  const f = state.fixes;
  if (!f || f.status === "running") {
    return head + renderChanges() + loader("Measuring changes on your build", "Path of Building tries support gems, gem levels and gear mods on a copy of your build and measures each one. Under a minute.") + skeleton(4);
  }
  if (f.status === "error") {
    return head + renderChanges() + `<div class="panel"><div class="panel-body" style="padding-top:16px"><p class="muted" style="margin:0 0 10px">The fixes could not be worked out. The other pages still work.</p><div class="error" style="margin:0">${esc(f.error)}</div></div></div>`;
  }
  const r = f.result;
  const guide = r.guide ? `<p class="note guide-note">This looks like a guide file with every option on; results assume you run all of it.</p>` : "";
  const problem = `<div class="panel brief-verdict lead"><div class="panel-body"><p>${esc(r.problem)}</p></div></div>`;
  const shown = r.fixes.slice(0, FIXES_SHOWN);
  const rest = r.fixes.slice(FIXES_SHOWN);
  const treeNote = f.tree === "running" ? "Searching the passive tree for a swap…"
    : f.tree === "error" ? "The passive tree search did not finish." : "";
  const list = r.fixes.length
    ? `<div class="section-head"><h2>Do these in this order</h2>${treeNote ? `<span class="meta">${treeNote}</span>` : ""}</div>
      <ol class="panel plan-steps">${shown.map((x, i) => renderFix(x, i, r)).join("")}</ol>
      ${rest.length ? `<details class="more-fixes"><summary>${rest.length} more</summary><ol class="panel plan-steps">${rest.map((x, i) => renderFix(x, i + FIXES_SHOWN, r)).join("")}</ol></details>` : ""}`
    : `<div class="section-head"><h2>Do these in this order</h2>${treeNote ? `<span class="meta">${treeNote}</span>` : ""}</div>
      <div class="panel"><div class="panel-body"><p class="muted" style="margin:0">No change Path of Building measured gives a score of 2 or more, so nothing is suggested.</p></div></div>`;
  const rule = `<p class="faint score-rule">${esc(r.scoreRule)} Cheapest first: free, then gold, then currency, then trade.</p>`;
  const unfixed = r.unfixed.length ? `<div class="panel"><div class="panel-body">${r.unfixed.map((u) => `<p class="muted" style="margin:0 0 6px">${esc(u)}</p>`).join("")}</div></div>` : "";
  const b = state.brief;
  const search = b?.status === "done" && b.result.search ? `<div class="panel search-panel">
      <div class="search-body">
        <div class="search-label">Vendor and stash search</div>
        <code class="search-code selectable">${esc(b.result.search.text)}</code>
        <div class="faint search-finds">Highlights ${esc(b.result.search.finds.join(", "))}. Paste it into the game's search (Ctrl+F); in game, Ctrl+Shift+F copies it too.</div>
      </div>
      <button class="btn small" data-action="copy-search">${state.searchCopied ? "Copied" : "Copy"}</button>
    </div>` : "";
  return head + renderChanges() + guide + problem + list + rule + unfixed + renderTransplant() + search;
}

const TRANSPLANT_MAX = 10;

// Compared with top players: builds the player pastes, each difference
// measured in the player's build.
function renderTransplant() {
  const t = state.transplant;
  const running = t.status === "running";
  const form = `<div class="panel"><div class="panel-body transplant-form">
      <label class="faint" for="transplant-paste">Up to ${TRANSPLANT_MAX} builds with your main skill and ascendancy, one per line: Path of Building codes (poe.ninja's Export to PoB gives one), or pobb.in or maxroll links.</label>
      <textarea class="paste transplant-paste" id="transplant-paste" spellcheck="false" ${running ? "disabled" : ""}>${esc(t.draft)}</textarea>
      <div class="step-actions"><button class="btn small" data-action="transplant" ${running ? 'aria-disabled="true"' : ""}>Compare</button></div>
    </div></div>`;
  let meta = "";
  let body = "";
  if (running) {
    body = loader(`Comparing with ${t.count} build${t.count === 1 ? "" : "s"}`, "Path of Building measures each difference on a copy of your build. About a minute.", "transplant");
  } else if (t.status === "error") {
    body = `<div class="error">${esc(t.error)}</div>`;
  } else if (t.status === "done") {
    const r = t.result;
    const of = r.references.length;
    const levels = r.references.map((x) => x.level).filter((x) => x != null);
    meta = `<span class="meta">${of} build${of === 1 ? "" : "s"} compared${levels.length ? `, at level ${Math.min(...levels)}${Math.max(...levels) > Math.min(...levels) ? `–${Math.max(...levels)}` : ""}` : ""}</span>`;
    const list = (items) => `<ol class="panel plan-steps">${items.map((u, i) => renderFix(u, i, r)).join("")}</ol>`;
    const refused = r.refused.map((line) => `<p class="note wrap">${esc(line)}</p>`).join("");
    const now = r.now.length ? list(r.now)
      : `<div class="panel"><div class="panel-body"><p class="muted" style="margin:0">No difference Path of Building measured gives a score of 2 or more in your build at your level.</p></div></div>`;
    const oneOff = r.oneOff.length ? `<details class="more-fixes"><summary>Only one build has these · ${r.oneOff.length}</summary>${list(r.oneOff)}</details>` : "";
    const later = r.later.length ? `<details class="more-fixes"><summary>Later, at a higher level · ${r.later.length}</summary>${list(r.later)}</details>` : "";
    const unmeasured = r.unmeasured.length ? `<details class="more-fixes"><summary>Popular, not measured · ${r.unmeasured.length}</summary>
        <div class="panel"><div class="panel-body">
          <p class="faint" style="margin:0 0 8px">Most of these builds have them, but Path of Building gives them no value in your build, so they are not ranked.</p>
          <ul class="lines counted">${r.unmeasured.map((u) => `<li><span>${esc(u.what)}</span><span class="faint">${u.count} of ${of}</span></li>`).join("")}</ul>
        </div></div></details>` : "";
    const rule = `<p class="faint score-rule">${esc(r.scoreRule)} Cheapest first: free, then gold, then currency, then trade. ${r.screened} changes screened, ${r.confirmed} measured in full.</p>`;
    body = refused + now + oneOff + later + unmeasured + rule;
  }
  return `<div class="section-head"><h2>Compared with top players</h2>${meta}</div>` + form + body;
}

async function runTransplant() {
  const t = state.transplant;
  const references = t.draft.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
  if (!references.length || t.status === "running") return;
  if (references.length > TRANSPLANT_MAX) {
    state.transplant = { ...t, status: "error", error: `At most ${TRANSPLANT_MAX} builds; ${references.length} lines were pasted.` };
    render();
    return;
  }
  const seq = state.loadSeq;
  state.transplant = { ...t, status: "running", count: references.length, result: null, error: null };
  render();
  try {
    const result = await invoke("transplant", { references, league: state.trade.league.trim() || null });
    if (seq !== state.loadSeq) return;
    state.transplant = { ...state.transplant, status: "done", result };
  } catch (err) {
    if (seq !== state.loadSeq) return;
    state.transplant = { ...state.transplant, status: "error", error: String(err) };
  }
  render();
}

// After a reload: every shown number that changed since the version before.
function renderChanges() {
  const c = state.changes;
  if (!c) return "";
  const old = new Map();
  for (const g of c.before.groups) for (const r of g.rows) old.set(r.stat, r.value);
  const rows = [];
  for (const g of state.overview.groups) {
    for (const r of g.rows) {
      const was = old.get(r.stat);
      if (!Number.isFinite(was) || !Number.isFinite(r.value)) {
        if ((was == null) !== (r.value == null)) rows.push({ g, r, was });
        continue;
      }
      if (Math.abs(r.value - was) < 1e-9 || fmt(r.value) === fmt(was)) continue;
      rows.push({ g, r, was });
    }
  }
  const percent = (g) => g.title === "Resistances" || /chance/i.test(g.title);
  const value = (g, r, v) => v == null ? "immune" : percent(g) || /Chance$/.test(r.stat) ? `${fmt(v)}%` : fmt(v);
  const change = (g, r, was) => {
    if (!Number.isFinite(was) || !Number.isFinite(r.value)) return "";
    if (percent(g) || /Chance$/.test(r.stat)) return `<span class="${tone(r.value - was)}">${pointChange(r.value - was)}</span>`;
    return `<span class="${tone(pct(was, r.value))}">${signed(pct(was, r.value))}</span>`;
  };
  const b0 = c.before.build, b1 = state.overview.build;
  const identity = [
    b0.level !== b1.level ? `level ${b0.level ?? "–"} → ${b1.level ?? "–"}` : null,
    b0.mainSkill !== b1.mainSkill ? `main skill ${b0.mainSkill ?? "none"} → ${b1.mainSkill ?? "none"}` : null,
  ].filter(Boolean);
  const body = rows.length
    ? `<table class="data changes-table">${rows.map(({ g, r, was }) => `<tr><td>${esc(g.title === "Largest hit survived" ? `${r.label} max hit` : g.title === "Resistances" ? `${r.label} resistance` : r.label)}</td><td class="num">${value(g, r, was)} <span class="faint">→</span> ${value(g, r, r.value)}</td><td class="num">${change(g, r, was)}</td></tr>`).join("")}</table>`
    : `<p class="muted" style="margin:0">None of the numbers shown here changed.</p>`;
  return `<div class="panel reload-changes lead">
    <div class="panel-head"><h2>What changed since the last version</h2><span class="meta">${identity.length ? esc(identity.join(" · ")) + " · " : ""}<button class="link" data-action="hide-changes">Hide</button></span></div>
    <div class="panel-body">${body}</div>
  </div>`;
}

// The in-game overlay: what it does, how to use it, and its switch.
// ---------------------------------------------------------------- campaign

async function loadCampaign() {
  try {
    state.campaign.view = await invoke("route_view");
    state.campaign.at = Date.now();
  } catch (err) {
    state.error = String(err);
  }
  render();
}

async function routeCall(command, args = {}) {
  const c = state.campaign;
  if (c.working) return null;
  c.working = true;
  state.error = null;
  try {
    c.view = await invoke(command, args);
    c.at = Date.now();
    return c.view;
  } catch (err) {
    state.error = String(err);
    return null;
  } finally {
    c.working = false;
    render();
  }
}

// Keeps the current step in view on the Campaign page as the route moves.
let followedStep = null;
function followRunStep() {
  const run = state.campaign.view?.run;
  if (state.view !== "campaign" || !run) { followedStep = null; return; }
  const key = `${run.route.id}:${run.index}`;
  if (key === followedStep) return;
  followedStep = key;
  document.querySelector(".run-step.now")?.scrollIntoView({ block: "center", behavior: "smooth" });
}

function nextKey() {
  return keyLabel(state.campaign.view?.keys?.[0] ?? "NumpadAdd");
}

function runElapsed(run) {
  return run.finished ?? run.elapsed + Math.floor((Date.now() - state.campaign.at) / 1000);
}

// The sidebar's note: the run's clock.
function campaignNote() {
  const run = state.campaign.view?.run;
  if (!run) return "";
  return run.finished != null ? "done" : clock(runElapsed(run));
}

const ROUTE_FORMAT = `# Act 2 in 40 minutes
source: Who it is from
link: https://mobalytics.gg/...
## Vastiri Outskirts
Something to do in this zone
Kill a boss | +10% Fire Resistance
Head to the next zone -> Next Zone Name`;

function renderCampaign() {
  const v = state.campaign.view;
  const head = `<div class="page-head"><div>
      <h1>Campaign</h1>
    </div></div>`;
  if (!v) return head + loader("Reading the routes", "", "campaign-loading");
  return head + (v.run ? renderRun(v) : renderRoutes(v)) + `
    <p class="note">${v.log
      ? `Zones come from the game's log file, ${esc(v.log)}: read only, nothing touches the game.`
      : `The game's log file was not found, so steps only end with ${esc(nextKey())}. Set it on Profit.`}</p>`;
}

function renderRoutes(v) {
  const off = state.campaign.working ? 'aria-disabled="true"' : "";
  const cards = v.routes.map((r) => `
    <div class="route-card">
      <div class="route-card-text">
        <strong>${esc(r.name)}</strong>
        <span class="muted">${r.steps} steps${r.source ? ` · ${r.link ? `<button class="link" data-open="${esc(r.link)}">${esc(r.source)}</button>` : esc(r.source)}` : ""}${r.best != null ? ` · best ${clock(r.best)}` : ""}</span>
      </div>
      <span class="route-card-actions">
        ${r.bundled ? "" : `<button class="link" data-action="route-remove" data-id="${esc(r.id)}" ${off}>Remove</button>`}
        <button class="btn primary small" data-action="route-start" data-id="${esc(r.id)}" ${off}>Start</button>
      </span>
    </div>`).join("");
  return `
    <div class="panel route-list">${cards}</div>
    <div class="section-head"><h2>Add a route</h2><span class="meta">from any guide, in a few lines</span></div>
    <div class="panel"><div class="panel-body">
      <textarea class="paste route-draft" id="route-draft" spellcheck="false" placeholder="${esc(ROUTE_FORMAT)}">${esc(state.campaign.draft)}</textarea>
      <div class="route-import-row">
        <details class="where-from"><summary>How to write one</summary>
          <ul>
            <li><strong># Name</strong> on the first line; <strong>source:</strong> and <strong>link:</strong> are optional.</li>
            <li><strong>## Zone</strong> starts the steps for a zone.</li>
            <li>One step per line. End it with <strong>-&gt; Zone</strong> and it ticks itself when you enter that zone (the name exactly as the game shows it). Without one, the next-step key (${esc(nextKey())}, set in Settings) ticks it.</li>
            <li>A permanent bonus goes after <strong>|</strong>: Mirrorbound asks about it if you move on without ticking it.</li>
          </ul>
        </details>
        <button class="btn" data-action="route-import" ${off}>Add route</button>
      </div>
    </div></div>`;
}

function renderRun(v) {
  const run = v.run;
  const off = state.campaign.working ? 'aria-disabled="true"' : "";
  const steps = run.route.steps;
  const elapsed = runElapsed(run);
  const last = run.done.reduce((l, d, i) => (d != null ? i : l), -1);
  const delta = run.best && last >= 0 ? run.done[last] - run.best[last] : null;
  const total = run.best?.[run.best.length - 1];
  const status = run.finished != null
    ? (total != null && run.finished <= total ? "Done: your best run" : "Done")
    : `Step ${run.index + 1} of ${steps.length}`;
  let section = null;
  const rows = steps.map((s, i) => {
    const sectionHead = s.section !== section ? `<div class="run-section">${esc(s.section)}${v.levels?.[s.section] ? `<span>level ${v.levels[s.section]}</span>` : ""}</div>` : "";
    section = s.section;
    const done = run.done[i];
    const vsBest = done != null && run.best ? done - run.best[i] : null;
    const cls = i === run.index && run.finished == null ? "now" : done != null ? "done" : "";
    const missed = run.skipped.includes(i);
    return `${sectionHead}<div class="run-step ${cls}">
      <span class="run-mark">${done != null ? "✓" : i === run.index ? "›" : ""}</span>
      <span class="run-text">${esc(s.text)}${s.reward ? ` <span class="run-reward">${esc(s.reward)}</span>` : ""}${missed ? `<span class="run-missed">Moved on without ticking it. <button class="link" data-action="route-confirm" data-step="${i}">I got it</button></span>` : ""}</span>
      <span class="run-time">${done != null ? clock(done) : ""}${vsBest != null ? ` <span class="${vsBest <= 0 ? "pos" : "neg"}">${clockDelta(vsBest)}</span>` : ""}</span>
    </div>`;
  }).join("");
  return `
    <div class="panel run-top">
      <div class="run-clock">
        <span class="run-name">${esc(run.route.name)}</span>
        <strong>${clock(elapsed)}</strong>
        <span class="muted">${status}${delta != null ? ` · <span class="${delta <= 0 ? "pos" : "neg"}">${clockDelta(delta)}</span> against your best` : total != null ? ` · best ${clock(total)}` : ""}</span>
      </div>
      <div class="run-actions">
        <button class="btn" data-action="route-back" ${off} title="${esc(keyLabel(state.campaign.view?.keys?.[1]))}">Back</button>
        ${run.finished == null ? `<button class="btn primary" data-action="route-next" ${off} title="${esc(nextKey())}">Next step</button>` : `<button class="btn primary" data-action="route-start" data-id="${esc(run.route.id)}" ${off}>Run again</button>`}
        <button class="link" data-action="route-stop" ${off}>Stop</button>
      </div>
    </div>
    <div class="panel run-steps">${rows}</div>`;
}

// ---------------------------------------------------------------- settings

async function loadSettings() {
  state.settings = await invoke("app_settings").catch(() => null);
  render();
}

async function changeSetting(command, args = {}) {
  try {
    state.settings = await invoke(command, args);
    state.error = null;
  } catch (err) {
    state.error = String(err);
  }
  render();
}

// Offered once to installs from before shortcuts existed.
function shortcutOffer() {
  const s = state.settings;
  return s?.shortcutsSupported && !s.shortcutsOffered && !s.startMenu;
}

function setupChoice(kind, label) {
  return `<label class="setup-choice"><input type="checkbox" class="check" data-setup="${kind}" ${state.setup[kind] ? "checked" : ""}><span>${label}</span></label>`;
}

function switchButton(on, action, kind = "") {
  return `<button class="switch ${on ? "on" : ""}" data-action="${action}" ${kind ? `data-kind="${kind}"` : ""} role="switch" aria-checked="${on}" title="${on ? "Turn off" : "Turn on"}"><i></i></button>`;
}

function settingRow(title, detail, control) {
  return `<div class="overlay-row"><div><strong>${title}</strong>${detail ? `<div class="muted">${detail}</div>` : ""}</div>${control}</div>`;
}

// A route key: shows the key, and listens for a new one when clicked.
function keyButton(which, key) {
  const listening = state.keyCapture === which;
  return `<button class="key-btn ${listening ? "listening" : ""}" data-action="capture-key" data-which="${which}" title="${listening ? "Esc to cancel" : "Click, then press a key or a mouse side button"}">${listening ? "Press a key or side button" : `<kbd>${esc(keyLabel(key))}</kbd>`}</button>`;
}

function updateStatus() {
  const c = state.updateCheck;
  if (!c || c.status === "checking") return "";
  if (c.status === "current") return ` <span class="faint">· up to date</span>`;
  if (c.status === "error") return ` <span class="neg">· could not check: ${esc(c.error)}</span>`;
  return "";
}

function updateButton() {
  const u = state.update;
  if (u?.status === "installing") return `<span class="faint">Updating…</span>`;
  if (u) return `<button class="btn small primary" data-action="update">Update to ${esc(u.release.version)}</button>`;
  const checking = state.updateCheck?.status === "checking";
  return `<button class="btn small" data-action="check-update" ${checking ? 'aria-disabled="true"' : ""}>${icon("reload", checking ? "spin" : "")}${checking ? "Checking" : "Check for updates"}</button>`;
}

function renderSettings() {
  const s = state.settings;
  const head = `<div class="page-head"><div>
      <h1>Settings</h1>
    </div></div>`;
  if (!s) return head + loader("Reading the settings", "", "settings-loading");
  const shortcuts = s.shortcutsSupported
    ? settingRow("Start menu", "", switchButton(s.startMenu, "set-shortcut", "startMenu"))
      + settingRow("Desktop shortcut", "", switchButton(s.desktop, "set-shortcut", "desktop"))
      + settingRow("Start with Windows", "Opens in the tray", switchButton(s.startWithWindows, "set-shortcut", "startWithWindows"))
    : settingRow("Start menu, desktop and start-up", "Windows only", "");
  return head + `
    <div class="section-head"><h2>Shortcuts</h2></div>
    <div class="panel overlay-panel">${shortcuts}</div>
    <div class="section-head"><h2>Tray</h2></div>
    <div class="panel overlay-panel">
      ${settingRow("Close to tray", "The overlay keeps running. Right-click the tray icon to quit.", switchButton(s.closeToTray, "set-tray"))}
    </div>
    <div class="section-head"><h2>Campaign</h2></div>
    <div class="panel overlay-panel">
      ${settingRow("Next step", "", keyButton("next", s.routeNext))}
      ${settingRow("Previous step", "", keyButton("back", s.routeBack))}
    </div>
    ${state.keyError ? `<div class="error">${esc(state.keyError)}</div>` : ""}
    <div class="section-head"><h2>Data</h2></div>
    <div class="panel overlay-panel">
      ${settingRow("Data folder", `<span class="selectable">${esc(s.dataFolder)}</span>`, `<button class="btn small" data-action="open-data">${icon("folder")}Open</button>`)}
    </div>
    <div class="section-head"><h2>About</h2></div>
    <div class="panel overlay-panel">
      ${settingRow("Mirrorbound", `<span class="selectable">${esc(state.app?.version ?? "")}</span>${updateStatus()}`, updateButton())}
      ${settingRow("Path of Building", `<span class="selectable">${esc(state.engine?.installed ?? "not installed")}${state.overview ? ` · passive tree ${esc(state.overview.build.treeVersion ?? "–")}` : ""}</span>`, "")}
    </div>`;
}

// ---------------------------------------------------------------- profit

async function openProfit() {
  await refreshProfit();
  const p = state.profit;
  // The exchange's prices: the mirror goal and exalts typed as divines.
  if (!p.market && !marketView()) {
    p.market = await invoke("market", { league: null }).catch(() => null);
    render();
  }
}

async function refreshProfit() {
  try {
    state.profit.report = await invoke("journal_report");
    state.profit.fetched = Date.now();
    state.profit.error = null;
  } catch (err) {
    state.profit.error = String(err);
  }
  render();
}

async function profitCall(command, args = {}) {
  const p = state.profit;
  if (p.working) return null;
  p.working = true;
  p.error = null;
  render();
  try {
    p.report = await invoke(command, args);
    p.fetched = Date.now();
    return p.report;
  } catch (err) {
    p.error = String(err);
    return null;
  } finally {
    p.working = false;
    render();
  }
}

function marketView() {
  const m = state.market;
  return m.now ?? (m.data?.snapshot ? m.data : null) ?? state.profit.market;
}

function exaltsPerDivine() {
  return marketView()?.exaltedPerDivine ?? null;
}

function mirrorPrice() {
  return marketView()?.gauges?.find((g) => /Mirror/.test(g.label))?.now ?? null;
}

// What the player typed, in divines: divines plus exalts at today's rate.
// null when nothing is typed; NaN when it cannot be read.
function wealthTyped(div, ex) {
  const d = String(div ?? "").trim();
  const e = String(ex ?? "").trim();
  if (!d && !e) return null;
  const dv = d ? parseAmount(d) : 0;
  const ev = e ? parseAmount(e) : 0;
  if (dv == null || ev == null || dv < 0 || ev < 0) return NaN;
  if (ev > 0) {
    const rate = exaltsPerDivine();
    if (!rate) return NaN;
    return dv + ev / rate;
  }
  return dv;
}

function openBuildName() {
  if (!state.overview) return null;
  if (state.source?.kind === "pob" && state.source.name) return state.source.name;
  const b = state.overview.build;
  return [b.ascendancy ?? b.class, b.mainSkill].filter(Boolean).join(" · ");
}

async function profitStart() {
  const p = state.profit;
  const wealth = wealthTyped(p.div, p.ex);
  if (wealth == null || Number.isNaN(wealth)) {
    p.error = Number.isNaN(wealth) && String(p.ex).trim() && !exaltsPerDivine()
      ? "The exalt rate is not loaded yet, so type your total in divines."
      : "Type what you own now, in divines.";
    return render();
  }
  const done = await profitCall("journal_start", {
    strategy: p.strategy,
    build: openBuildName(),
    wealth,
    tzOffsetMinutes: -new Date().getTimezoneOffset(),
  });
  if (done) { p.div = ""; p.ex = ""; render(); }
}

async function profitEnd() {
  const p = state.profit;
  const wealth = wealthTyped(p.endDiv, p.endEx);
  if (wealth == null || Number.isNaN(wealth)) {
    p.error = "Type what you own now, in divines, to end the session.";
    return render();
  }
  const done = await profitCall("journal_end", { wealth });
  if (done) { p.endDiv = ""; p.endEx = ""; p.strategy = ""; render(); }
}

async function profitDecide() {
  const p = state.profit;
  const num = (v) => parseAmount(v) ?? NaN;
  const spent = num(p.spent);
  const got = num(p.got);
  if (!Number.isFinite(spent) || !Number.isFinite(got)) {
    p.error = "Type what it cost and what you got back, in divines (0 if nothing).";
    return render();
  }
  const done = await profitCall("journal_decide", { kind: p.kind, what: p.what, spent, got });
  if (done) { p.what = ""; p.spent = ""; p.got = ""; render(); }
}

// The rail's note: a running session's clock.
function profitNote() {
  const a = state.profit.report?.active;
  if (!a) return "";
  return a.paused ? "paused" : duration(liveSeconds(a));
}

function liveSeconds(a) {
  return a.seconds + (a.paused ? 0 : Math.floor((Date.now() - state.profit.fetched) / 1000));
}

// A rate from a few minutes of play says nothing: it is shown from this much.
const RATE_SECONDS = 600;

function rate(row) {
  return row.seconds >= RATE_SECONDS ? divines(row.perHour) : `<span class="faint" title="Too little play to give a rate">–</span>`;
}

const VERDICT = {
  best: ["Your best earner", "pos"],
  above: ["Above your average", "pos"],
  below: ["Below average: do less", "differs"],
  losing: ["Losing money: stop", "neg"],
};

function verdictText(row) {
  if (row.verdict === "unsure") return [`Judged after ${duration(Math.max(60, 3600 - row.seconds))} more`, "faint"];
  return VERDICT[row.verdict] ?? [row.verdict, ""];
}

function renderProfit() {
  const p = state.profit;
  const r = p.report;
  const head = `<div class="page-head"><div>
      <h1>Profit</h1>
    </div></div>`;
  const error = p.error ? `<div class="error">${esc(p.error)}</div>` : "";
  if (!r) return head + error + loader("Opening the journal", "", "profit-loading");
  return head + error + `
    <div class="grid cols-2 profit">
      <div class="stack">
        ${renderSession(r)}
        ${renderEarners(r)}
      </div>
      <div class="stack">
        ${renderMirror(r)}
        ${renderDecisions(r)}
      </div>
    </div>
    ${renderSessions(r)}
    ${renderLogStatus(r)}`;
}

function wealthInputs(divId, exId, div, ex) {
  const rate = exaltsPerDivine();
  const total = wealthTyped(div, ex);
  const preview = total != null && Number.isFinite(total) && String(ex).trim()
    ? `<span class="faint">= ${divines(total)}</span>` : "";
  return `<div class="wealth">
      <label class="field"><span class="field-label">Divines</span><input class="input" id="${divId}" value="${esc(div)}" inputmode="decimal" autocomplete="off" placeholder="0"></label>
      <label class="field"><span class="field-label">Exalted</span><input class="input" id="${exId}" value="${esc(ex)}" inputmode="decimal" autocomplete="off" placeholder="0" ${rate ? "" : 'title="Loading the exchange rate"'}></label>
      ${preview}
    </div>`;
}

function renderSession(r) {
  const p = state.profit;
  const off = p.working ? 'aria-disabled="true"' : "";
  const a = r.active;
  if (!a) {
    return `<div class="panel">
      <div class="panel-head"><h2>Start a session</h2><span class="meta">${state.overview ? esc(openBuildName()) : "no build open"}</span></div>
      <div class="panel-body session-form">
        <label class="field wide"><span class="field-label">What you are doing</span>
          <input class="input" id="p-strategy" value="${esc(p.strategy)}" autocomplete="off" placeholder="e.g. Breach maps, Ritual, bossing, campaign">
        </label>
        ${r.knownStrategies.length ? `<div class="chips">${r.knownStrategies.slice(0, 8).map((n) => `<button class="chip ${n === p.strategy ? "on" : ""}" data-action="p-pick" data-name="${esc(n)}">${esc(n)}</button>`).join("")}</div>` : ""}
        <div class="field-label">What you own now (count everything: stash and inventory)</div>
        ${wealthInputs("p-div", "p-ex", p.div, p.ex)}
        <button class="btn primary" data-action="p-start" ${off}>Start session</button>
      </div>
    </div>`;
  }
  const play = a.areas.filter((x) => !x.hideout && x.seconds > 0);
  const hideout = a.areas.filter((x) => x.hideout).reduce((n, x) => n + x.seconds, 0);
  return `<div class="panel session-live">
    <div class="panel-head"><h2>${esc(a.strategy)}</h2><span class="meta">${a.build ? esc(a.build) : ""}</span></div>
    <div class="panel-body">
      <div class="clock"><strong>${duration(liveSeconds(a))}</strong><span class="muted">${a.paused ? "paused" : "playing"} · started with ${divines(a.wealthStart)}</span></div>
      ${play.length ? `<div class="areas">${play.slice(0, 6).map((x) => `<span>${esc(x.name)} <b>${duration(x.seconds)}</b></span>`).join("")}${hideout ? `<span class="faint">Hideout ${duration(hideout)}</span>` : ""}</div>`
        : `<div class="faint areas-none">${r.log.path ? "Areas show here as you play." : "The game log was not found, so areas are not tracked."}</div>`}
      <div class="field-label end-label">To end it, type what you own now</div>
      ${wealthInputs("p-end-div", "p-end-ex", p.endDiv, p.endEx)}
      <div class="session-actions">
        <button class="btn primary" data-action="p-end" ${off}>End session</button>
        <button class="btn" data-action="${a.paused ? "p-resume" : "p-pause"}" ${off}>${a.paused ? "Resume" : "Pause"}</button>
        <button class="link" data-action="p-discard" ${off}>Discard</button>
      </div>
    </div>
  </div>`;
}

function renderEarners(r) {
  const rows = r.strategies;
  if (!rows.length) {
    return `<div class="panel"><div class="panel-head"><h2>What earns you the most</h2></div>
      <div class="panel-body"><div class="muted">Nothing yet. After your first session, each strategy shows here with what it earns an hour. A strategy is judged after an hour of play.</div></div></div>`;
  }
  const table = (list, first = "Strategy") => `<table class="data earners">
      <thead><tr><th>${first}</th><th>Played</th><th>Earned</th><th>Per hour</th></tr></thead>
      <tbody>${list.map((e) => {
        const [word, cls] = verdictText(e);
        return `<tr><td><div>${esc(e.name)}</div><small class="${cls}">${word}</small></td><td>${duration(e.seconds)}</td><td class="${tone(e.gained)}">${divines(e.gained, true)}</td><td class="big">${rate(e)}</td></tr>`;
      }).join("")}</tbody></table>`;
  const builds = r.builds.length
    ? `<div class="label builds-label">The same by build</div>${table(r.builds, "Build")}` : "";
  return `<div class="panel">
    <div class="panel-head"><h2>What earns you the most</h2><span class="meta">${r.overall && r.overall.seconds >= RATE_SECONDS ? `${divines(r.overall.perHour)} an hour on average` : ""}</span></div>
    <div class="panel-body">${table(rows)}${builds}</div>
  </div>`;
}

function renderMirror(r) {
  const price = mirrorPrice();
  const owned = r.active ? r.active.wealthStart : r.latestWealth;
  const best = r.strategies.find((e) => e.verdict !== "unsure" && e.perHour > 0);
  if (!price) {
    return `<div class="panel"><div class="panel-head"><h2>Your first mirror</h2></div>
      <div class="panel-body"><div class="muted">${state.profit.market === null && !marketView() ? "Reading the mirror's price from the currency exchange…" : "The exchange's mirror price is not available right now."}</div></div></div>`;
  }
  const share = owned != null ? Math.min(1, owned / price) : 0;
  const left = owned != null ? Math.max(0, price - owned) : price;
  const eta = best && left > 0 ? `At ${esc(best.name)} (${divines(best.perHour)} an hour, your best so far): about <strong>${duration(left / best.perHour * 3600)}</strong> of play.` : best ? "You own enough for one." : "Play an hour on a strategy and this shows how long a mirror takes at your rate.";
  return `<div class="panel">
    <div class="panel-head"><h2>Your first mirror</h2><span class="meta">${divines(price)} on the exchange now</span></div>
    <div class="panel-body">
      <div class="mirror-bar">${owned != null ? `<i style="width:${(share * 100).toFixed(1)}%"></i>` : ""}</div>
      <div class="mirror-numbers"><span>${owned != null ? `${divines(owned)} owned` : "Start a session to count what you own"}</span><span>${owned != null ? `${(share * 100).toFixed(share < 0.1 ? 1 : 0)}%` : ""}</span></div>
      <p class="muted mirror-eta">${eta}</p>
    </div>
  </div>`;
}

const KINDS = [["craft", "Craft"], ["flip", "Flip"], ["buy", "Buy"], ["other", "Other"]];
const KIND_WORD = { craft: "Crafting", flip: "Flipping", buy: "Buying", other: "Other" };

function renderDecisions(r) {
  const p = state.profit;
  const off = p.working ? 'aria-disabled="true"' : "";
  const totals = r.decisionKinds.length
    ? `<table class="data kinds"><tbody>${r.decisionKinds.map((k) => `<tr><td>${KIND_WORD[k.kind] ?? esc(k.kind)} <span class="faint">${k.count}×</span></td><td class="faint">spent ${divines(k.spent)}, got ${divines(k.got)}</td><td class="big ${tone(k.net)}">${divines(k.net, true)}</td></tr>`).join("")}</tbody></table>` : "";
  const recent = r.decisions.slice(0, 8);
  return `<div class="panel">
    <div class="panel-head"><h2>Crafts, flips and buys</h2><span class="meta">did it pay?</span></div>
    <div class="panel-body">
      <div class="decide">
        <select id="p-kind" class="input">${KINDS.map(([v, l]) => `<option value="${v}" ${p.kind === v ? "selected" : ""}>${l}</option>`).join("")}</select>
        <input class="input" id="p-what" value="${esc(p.what)}" placeholder="What you did" autocomplete="off">
        <input class="input num" id="p-spent" value="${esc(p.spent)}" placeholder="Spent" inputmode="decimal" autocomplete="off" title="Divines spent">
        <input class="input num" id="p-got" value="${esc(p.got)}" placeholder="Worth now" inputmode="decimal" autocomplete="off" title="Divines it sold for, or is worth now">
        <button class="btn" data-action="p-decide" ${off}>Add</button>
      </div>
      ${totals}
      ${recent.length ? `<ul class="lines decisions">${recent.map((d) => `<li><span class="slot">${KIND_WORD[d.kind] ?? esc(d.kind)}</span><span>${esc(d.what)} <span class="${tone(d.got - d.spent)}">${divines(d.got - d.spent, true)}</span></span><button class="link forget" data-action="p-forget-decision" data-id="${d.id}" aria-label="Remove">${icon("close")}</button></li>`).join("")}</ul>` : `<div class="faint">Log what you spend and what it sold for or is worth now, and this shows whether crafting and flipping actually pay you.</div>`}
    </div>
  </div>`;
}

function renderSessions(r) {
  if (!r.sessions.length) return "";
  return `<div class="section-head"><h2>Sessions</h2><span class="meta">${r.sessions.length}</span></div>
    <div class="panel"><div class="panel-body sessions-body"><table class="data sessions">
      <thead><tr><th>When</th><th>Strategy</th><th>Where the time went</th><th>Played</th><th>Earned</th><th>Per hour</th><th></th></tr></thead>
      <tbody>${r.sessions.slice(0, 20).map((s) => `<tr>
        <td class="faint">${new Date(s.started * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" })}</td>
        <td><div>${esc(s.strategy)}</div>${s.build ? `<small class="faint">${esc(s.build)}</small>` : ""}</td>
        <td class="areas-cell">${s.areas.map((a) => `${esc(a.name)} ${duration(a.seconds)}`).join(" · ") || `<span class="faint">–</span>`}</td>
        <td>${duration(s.seconds)}</td>
        <td class="${tone(s.gained)}">${divines(s.gained, true)}</td>
        <td class="big">${rate(s)}</td>
        <td><button class="link forget" data-action="p-forget-session" data-id="${s.id}" title="Remove this session">×</button></td>
      </tr>`).join("")}</tbody></table></div></div>`;
}

function renderLogStatus(r) {
  const p = state.profit;
  const log = r.log;
  return `<p class="note log-status">${log.path
    ? `Areas come from the game's log file, ${esc(log.path)}. It is read, never written, and nothing touches the game. ${log.chosen ? `<button class="link" data-action="p-log-auto">Look in the usual places instead</button>` : ""}`
    : `The game's log file (Client.txt, in your Path of Exile 2 folder under logs) was not found in the usual places. Paste its full path to track the areas you play:`}</p>
    ${log.path ? "" : `<div class="log-pick"><input class="input" id="p-log" value="${esc(p.logPath)}" placeholder="C:\\…\\Path of Exile 2\\logs\\Client.txt" autocomplete="off"><button class="btn small" data-action="p-log-save">Use this file</button></div>`}`;
}

function renderOverlay() {
  const on = state.overlayOn;
  const taken = (state.app?.hotkeysTaken ?? []).map((k) => k.replace("CommandOrControl", "Ctrl"));
  const takenNote = taken.length
    ? `<div class="verdict warn"><strong>${esc(taken.join(" and "))} ${taken.length === 1 ? "is" : "are"} taken</strong><span class="muted">Another program, or another copy of Mirrorbound still running, holds ${taken.length === 1 ? "it" : "them"}. Close it (Task Manager shows it) and start Mirrorbound again to use ${taken.length === 1 ? "it" : "them"}.</span></div>`
    : "";
  return `
    <div class="page-head"><div>
      <h1>Overlay</h1>
    </div></div>
    ${takenNote}
    <div class="panel overlay-panel">
      <div class="overlay-row">
        <div><strong>Check items I copy in game</strong><div class="muted">Hover an item and press Ctrl+C. Path of Building tries it in every slot it fits on your open build, and the verdict shows at the top right of the screen.</div></div>
        ${switchButton(on, "overlay-switch")}
      </div>
      <div class="overlay-row">
        <div><strong>Build card</strong><div class="muted">Ctrl+Shift+D shows or hides your build's key numbers, resistances and next steps. Pressed while an item verdict shows, it dismisses that first.</div></div>
        <button class="btn small" data-action="overlay-preview">Show it now</button>
      </div>
      <div class="overlay-row">
        <div><strong>Vendor and stash search</strong><div class="muted">Ctrl+Shift+F copies a search for what your build needs (its missing resistances, the skill levels worth most). Paste it with Ctrl+V into a vendor or stash search to highlight those items.</div></div>
      </div>
    </div>
    <div class="section-head"><h2>Setting it up</h2></div>
    <ol class="panel overlay-steps">
      <li><span>1</span><div>Run Path of Exile 2 in <strong>Windowed Fullscreen</strong> (Options, Graphics, Display Mode). Nothing can draw over exclusive fullscreen.</div></li>
      <li><span>2</span><div>Keep Mirrorbound open, with the build you play.</div></li>
      <li><span>3</span><div>Copy an item in game with <strong>Ctrl+C</strong>. The result also lands on Items here.</div></li>
    </ol>
    <p class="note">The overlay never touches the game: it sends no keys, reads no memory and takes no clicks or focus. It reads only item text you copy yourself, with the game's own Ctrl+C.</p>`;
}

// Market: what currencies did from this day of past leagues on.
const MARKET_ROWS = 30;

function marketPrice(divines, exPerDiv) {
  if (divines == null) return "";
  if (exPerDiv && divines < 1) {
    const ex = divines * exPerDiv;
    return `${ex < 10 ? ex.toFixed(1) : Math.round(ex).toLocaleString("en-US")} ex`;
  }
  return `${divines < 10 ? divines.toFixed(2) : Math.round(divines).toLocaleString("en-US")} div`;
}

// Today's prices, most traded first: for a league past the days covered.
function renderPrices(v, filter) {
  const m = state.market;
  const all = v.prices.filter((p) => !filter || p.name.toLowerCase().includes(filter));
  const shown = m.all || filter ? all : all.slice(0, MARKET_ROWS * 2);
  const half = Math.ceil(shown.length / 2);
  const table = (rows) => `<table class="data market-table">
    <thead><tr><th>Currency</th><th>Now</th><th>Traded</th></tr></thead>
    <tbody>${rows.map((p) => `<tr><td>${esc(p.name)}</td><td>${esc(marketPrice(p.divines, v.exaltedPerDivine))}</td><td class="faint">${Math.round(p.traded).toLocaleString("en-US")} div</td></tr>`).join("")}</tbody>
  </table>`;
  return `<div class="panel">
    <div class="panel-head"><h2>Prices now</h2><span class="meta">${all.length} currencies · volume-weighted, last ${(v.snapshot.to - v.snapshot.from) / 3600} hours · traded in Divines' worth</span></div>
    <div class="panel-body">${shown.length ? `<div class="grid cols-2">${table(shown.slice(0, half))}${table(shown.slice(half))}</div>` : `<p class="muted">None${filter ? " matching" : ""}.</p>`}
    ${!m.all && !filter && all.length > shown.length ? `<button class="link" data-action="market-all" style="margin-top:10px">Show all ${all.length}</button>` : ""}
    </div></div>`;
}

function marketRule(t) {
  return t.week.verdict !== "unclear" ? t.week : (t.later ?? t.week);
}

function renderMarket() {
  const m = state.market;
  const head = `
    <div class="page-head"><div>
      <h1>Market</h1>
    </div>
    <div class="seg">
      <button class="${m.mode === "now" ? "on" : ""}" data-market-mode="now">League now</button>
      <button class="${m.mode === "start" ? "on" : ""}" data-market-mode="start">League start</button>
    </div></div>`;
  if (!m.data) {
    if (m.error) return head + `<div class="error">${esc(m.error)}</div><button class="btn small" data-action="market-retry" style="margin-top:12px">Try again</button>`;
    return head + loader("Reading the Currency Exchange", "GGG's hourly trade records. The first visit finds the league's start; later visits are quick.");
  }
  const v = m.data;
  const snap = v.snapshot;
  const live = !!snap;
  const pastHistory = m.mode === "now" && !!snap && snap.day > v.ruleDays;
  const controls = m.mode === "now"
    ? `<div class="market-controls">
        <label class="field"><span class="label field-label">League</span>
          <select id="market-league" class="input" ${m.loading ? "disabled" : ""}>
            <option value="">Most active challenge league</option>
            ${(m.leagues ?? []).filter((l) => l.markets >= 50).map((l) => `<option value="${esc(l.name)}" ${l.name === m.league ? "selected" : ""}>${esc(l.name)}</option>`).join("")}
          </select></label>
        <button class="btn small" data-action="market-retry" ${m.loading ? 'aria-disabled="true"' : ""}>Refresh</button>
        ${snap ? `<span class="muted">${esc(snap.league)}, day ${snap.day}. Prices from the last ${(snap.to - snap.from) / 3600} hours of trades.</span>` : ""}
      </div>`
    : `<div class="market-controls">
        <label class="field"><span class="label field-label">Day of the league</span>
          <select id="market-day" class="input" ${m.loading ? "disabled" : ""}>
            ${Array.from({ length: v.ruleDays - 1 }, (_, i) => i + 2).map((d) => `<option value="${d}" ${d === m.day ? "selected" : ""}>Day ${d}</option>`).join("")}
          </select></label>
        <span class="muted">Day 2 is the first full day of trading. Rules are given up to day ${v.ruleDays}, where they were tested to hold.</span>
      </div>`;
  const late = pastHistory
    ? `<div class="verdict"><strong>No rules this late</strong><span class="muted">${esc(snap.league)} is on day ${snap.day}. Rules are given up to day ${v.ruleDays}: tested on past leagues left out of the data, later ones were barely better than a guess. Below are today's prices. For a new league, use League start.</span></div>`
    : "";
  const tested = v.accuracy && !pastHistory
    ? `<p class="tested">All currencies: on each past league left out of the data in turn, the rules from day ${v.accuracy.day} were right <strong>${Math.round(v.accuracy.right * 100)}%</strong> of the time over the following week (${v.accuracy.rules} rules), against ${Math.round(v.accuracy.naive * 100)}% for the best naive guess.</p>`
    : "";
  const moveRow = (t) => {
    const p = marketRule(t);
    const now = live && t.now ? `<span class="faint">${esc(marketPrice(t.now.divines, v.exaltedPerDivine))}</span>` : "";
    return `<div class="move-row" title="${esc(p.changes.map((c) => `${c.league}: ${c.change >= 0 ? "+" : ""}${Math.round(c.change * 100)}%`).join("\n"))}">
      <span>${esc(t.name)}</span>${now}
      <span class="${p.median < 0 ? "neg" : "pos"}">${p.median >= 0 ? "+" : "−"}${Math.abs(Math.round(p.median * 100))}% <span class="faint">by day ${p.toDay}</span></span>
    </div>`;
  };
  const mv = v.moves && !pastHistory ? v.moves : null;
  const summary = mv ? `<div class="panel moves lead">
    <div class="panel-head"><h2>Day ${mv.day}: what to do with your currency</h2><span class="meta">the 50 currencies traded most · changes in Divine Orbs</span></div>
    <div class="panel-body">
      <div class="moves-grid">
        <div><div class="label">Convert away from</div>${mv.sell.map(moveRow).join("") || `<p class="muted">Nothing reliable.</p>`}</div>
        <div><div class="label">Keep, or buy</div>${mv.keep.map(moveRow).join("") || `<p class="muted">Nothing reliable.</p>`}</div>
      </div>
      ${mv.accuracy ? `<p class="tested">Tested on these currencies: right <strong>${Math.round(mv.accuracy.right * 100)}%</strong> of the time over the following week (${mv.accuracy.rules} rules) on past leagues left out of the data, against ${Math.round(mv.accuracy.naive * 100)}% for the best naive guess.</p>` : ""}
    </div></div>` : "";
  const whole = (x) => Math.round(x).toLocaleString("en-US");
  const gauges = `<div class="tiles two">${v.gauges.map((g) => {
    const past = g.past.map(([, x]) => x);
    const value = g.now != null
      ? whole(g.now)
      : past.length ? `${whole(Math.min(...past))} – ${whole(Math.max(...past))}` : "–";
    return `<div class="tile">
      <div class="label">${esc(g.label)}</div>
      <div class="value">${value}</div>
      <div class="sub">${g.now != null ? "Now. " : "Past leagues. "}Day ${g.day}: ${g.past.length ? g.past.map(([l, x]) => `${esc(l)} ${whole(x)}`).join(" · ") : "no trades"}</div>
    </div>`;
  }).join("")}</div>`;
  const filter = m.filter.trim().toLowerCase();
  const rows = (verdict) => v.timings
    .filter((t) => marketRule(t).verdict === verdict)
    .filter((t) => !filter || t.name.toLowerCase().includes(filter))
    .sort((a, b) => m.sort === "traded"
      ? b.tradedFirstWeek - a.tradedFirstWeek
      : Math.abs(marketRule(b).median) - Math.abs(marketRule(a).median));
  const list = (verdict, title, hint) => {
    const all = rows(verdict);
    const shown = m.all || filter ? all : all.slice(0, MARKET_ROWS);
    return `<div class="panel">
      <div class="panel-head"><h2>${title}</h2><span class="meta">${all.length} · ${hint}</span></div>
      <div class="panel-body"><table class="data market-table">
        <thead><tr><th>Currency</th>${live ? "<th>Now</th>" : ""}<th>Change</th><th>Leagues</th></tr></thead>
        <tbody>${shown.map((t) => {
          const p = marketRule(t);
          const detail = p.changes.map((c) => `${c.league}: ${c.change >= 0 ? "+" : ""}${Math.round(c.change * 100)}%`).join("\n");
          return `<tr title="${esc(`Day ${p.fromDay} to day ${p.toDay}, in Divine Orbs\n${detail}`)}">
            <td>${esc(t.name)}</td>
            ${live ? `<td>${esc(marketPrice(t.now?.divines, v.exaltedPerDivine))}</td>` : ""}
            <td class="${p.median < 0 ? "neg" : "pos"}">${p.median >= 0 ? "+" : "−"}${Math.abs(Math.round(p.median * 100))}% <span class="faint">by day ${p.toDay}</span></td>
            <td>${p.agree} of ${p.leagues}</td>
          </tr>`;
        }).join("") || `<tr><td colspan="${live ? 4 : 3}" class="muted">None${filter ? " matching" : ""}.</td></tr>`}</tbody>
      </table>
      ${!m.all && !filter && all.length > MARKET_ROWS ? `<button class="link" data-action="market-all" style="margin-top:10px">Show all ${all.length}</button>` : ""}
      </div></div>`;
  };
  const search = `<div class="market-search">
    <input id="market-filter" class="input" type="search" placeholder="Find a currency" value="${esc(m.filter)}" spellcheck="false">
    ${pastHistory ? "" : `<div class="seg">
      <button class="${m.sort === "traded" ? "on" : ""}" data-market-sort="traded" title="Currencies traded most in a league's first week first: the ones you are likely to hold">Most traded</button>
      <button class="${m.sort === "change" ? "on" : ""}" data-market-sort="change">Biggest change</button>
    </div>`}
  </div>`;
  const lists = pastHistory ? renderPrices(v, filter) : `<div class="grid cols-2 market-lists">
    ${list("falls", "Sell early: usually loses value", "change in Divines")}
    ${list("rises", "Hold, or buy early: usually gains value", "change in Divines")}
  </div>`;
  const note = `<p class="note">Changes are in Divine Orbs: the median over ${esc(v.history.join(", "))} (measured ${esc(v.generated)}), from day ${v.patternDay}. Divines themselves gain against Exalted and Chaos Orbs early in a league, so most currencies fall in Divines. Hover a row for each league's change. Past leagues are evidence, not a promise: 1.0 is a new economy.</p>`;
  const detail = pastHistory ? "" : `<div class="section-head"><h2>Every currency with a rule</h2></div>${tested}`;
  return head + controls + late + (m.loading ? `<div class="track indeterminate" style="margin-bottom:14px"><i></i></div>` : "") + summary + gauges + detail + search + lists + (pastHistory ? "" : note);
}

// The AI coach: questions about the build, answered by Claude working
// through Path of Building, every number checked.
const SUGGESTIONS = [
  "What should I improve first, and why?",
  "What is most likely to kill me, and how do I fix it?",
  "Which gear slot is my weakest, and what should I look for?",
  "Explain how my damage works, and what scales it best.",
];

// With no build open: what the coach can answer from game data, the
// market and the allowed sites.
const GENERAL_SUGGESTIONS = [
  "What does Headhunter do, and which builds want it?",
  "Which currencies should I sell early in a new league?",
  "How does armour work against big physical hits?",
  "How do I cap my resistances after the act penalties?",
];

function renderAsk() {
  const ask = state.ask;
  const st = ask.status;
  const head = `
    <div class="page-head"><div>
      <h1>Assistant</h1>
    </div>${st?.key ? renderModelPicker() : ""}</div>`;
  if (!st) return `<div class="ask-page">${head}</div>`;
  if (!st.key) return `<div class="ask-page">${head}${renderKeySetup()}</div>`;
  const thread = ask.thread.length
    ? `<div class="thread">${ask.thread.map(renderExchange).join("")}</div>`
    : `${state.overview ? "" : `<p class="ask-general muted">No build is open: the assistant answers from Path of Building's game data, the Currency Exchange and the PoE2 wiki and guide sites. Open a build for answers measured on it.</p>`}<div class="suggestions">${(state.overview ? SUGGESTIONS : GENERAL_SUGGESTIONS).map((q) => `<button class="suggestion" data-ask="${esc(q)}" ${ask.working ? 'aria-disabled="true"' : ""}>${esc(q)}</button>`).join("")}</div>`;
  const composer = `
    <div class="composer">
      <textarea id="ask-input" class="paste ask-input" rows="2" spellcheck="true" placeholder="${state.overview ? "Ask about your build" : "Ask about an item, a gem, a mechanic or the market"}" ${ask.working ? "disabled" : ""}>${esc(ask.draft)}</textarea>
      <div class="composer-actions">
        <span class="faint">Enter to send, Shift+Enter for a new line</span>
        <span class="composer-buttons">
          ${ask.thread.length && !ask.working ? `<button class="link" data-action="new-conversation">New conversation</button>` : ""}
          ${ask.working
            ? `<button class="btn" data-action="stop-answer">Stop</button>`
            : `<button class="btn primary" data-action="ask">Ask</button>`}
        </span>
      </div>
    </div>`;
  const keyLine = `<p class="key-line faint">${st.key === "saved"
    ? `Your API key is saved in Windows Credential Manager. Questions are billed to your Anthropic account. <button class="link" data-action="remove-key">Remove key</button>`
    : "Using the API key in ANTHROPIC_API_KEY. Questions are billed to that Anthropic account."}</p>`;
  return `<div class="ask-page">${head}${thread}${composer}${keyLine}</div>`;
}

function renderModelPicker() {
  const ask = state.ask;
  return `<label class="field"><span class="label field-label">Model</span>
    <select id="ask-model" class="input" ${ask.working ? "disabled" : ""}>
      ${ask.status.models.map((m) => `<option value="${esc(m.id)}" ${m.id === ask.model ? "selected" : ""}>${esc(m.name)} · ${esc(m.note)}</option>`).join("")}
    </select></label>`;
}

function renderKeySetup() {
  return `<div class="panel setup"><div class="panel-body">
    <h2>Set up the assistant</h2>
    <p class="muted">Runs on your own Anthropic API key. Each answer shows what it cost.</p>
    <ol class="how">
      <li>Sign in to the Anthropic Console and add credit under Billing.</li>
      <li>Create an API key under API keys and copy it.</li>
      <li>Paste it here.</li>
    </ol>
    <div class="key-form">
      <input id="api-key" class="input" type="password" autocomplete="off" spellcheck="false" placeholder="sk-ant-…" value="${esc(state.ask.keyDraft)}">
      <button class="btn primary" data-action="save-key">Save key</button>
      <button class="link" data-open="https://platform.claude.com/">Open the Anthropic Console</button>
    </div>
    <p class="faint small">The key is saved in Windows Credential Manager, not in a file, and is only sent to Anthropic.</p>
  </div></div>`;
}

function renderExchange(entry) {
  const question = `<div class="question">${esc(entry.question)}</div>`;
  if (entry.live) return question + `<div class="answer" id="ask-live">${renderLive(entry.live)}</div>`;
  if (entry.error) return question + `<div class="error" style="margin:0">${esc(entry.error)}</div>`;
  if (!entry.answer) return question;
  return question + `<div class="answer">${renderAnswer(entry.answer)}</div>`;
}

function renderLive(live) {
  const steps = live.steps.length
    ? `<ol class="live-steps">${live.steps.map((step) => `<li>${esc(step)}</li>`).join("")}</ol>`
    : "";
  const text = live.text ? `<div class="md writing">${markdown(live.text, [], [])}</div>` : "";
  const status = live.text ? "Writing" : live.steps.length ? "Checking in Path of Building" : "Thinking";
  return `${steps}${text}<div class="live-status">${SIGIL}<span>${status}</span></div>`;
}

function renderAnswer(a) {
  const body = `<div class="md">${markdown(a.text, a.unverified, a.sources)}</div>`;
  const sources = a.sources.length
    ? `<ol class="sources">${a.sources.map((src) => `<li>${src.url
        ? `<button class="link" data-open="${esc(src.url)}">${esc(src.title || src.url)}</button>`
        : esc(src.title)}${src.quote ? `<span class="faint"> “${esc(src.quote)}”</span>` : ""}</li>`).join("")}</ol>`
    : "";
  const check = a.unverified.length
    ? `<p class="number-check warn"><mark class="unverified">Marked</mark> numbers were not found in Path of Building's results or a cited source. Check them before you act on them.</p>`
    : a.numbersChecked
      ? `<p class="number-check ok">Every number was found in Path of Building's results or a cited source.</p>`
      : "";
  const note = a.note ? `<p class="number-check warn">${esc(a.note)}</p>` : "";
  const model = state.ask.status?.models.find((m) => m.id === a.model)?.name ?? a.model;
  const cost = a.cost == null ? "" : ` · $${a.cost < 0.1 ? a.cost.toFixed(3) : a.cost.toFixed(2)}`;
  const steps = a.steps.length
    ? `<details class="checked"><summary>How this was checked · ${a.steps.length} ${a.steps.length === 1 ? "step" : "steps"}</summary><ol>${a.steps.map((step) => `<li>${esc(step)}</li>`).join("")}</ol></details>`
    : "";
  return `${body}${note}${check}${sources}<div class="answer-foot">${steps}<span class="faint">${esc(model)}${cost}</span></div>`;
}

// The landing page: can the numbers be trusted, the key numbers, what to
// fix first, and where to go next.
function renderDiagnosisPage() {
  const o = state.overview;
  // As the coach reads it: Full DPS when PoB gives one above zero, else the
  // main skill's combined DPS.
  const full = stat("Offence", "FullDPS") > 0 ? stat("Offence", "FullDPS") : null;
  const dmg = full ?? stat("Offence", "CombinedDPS");
  const hits = (o.groups.find((g) => g.title === "Largest hit survived")?.rows ?? []).filter((h) => Number.isFinite(h.value)).sort((a, b) => a.value - b.value);
  const smallest = hits[0];
  const life = stat("Pools", "Life");
  const es = stat("Pools", "EnergyShield");
  const r = o.reproduction;

  const verdict = r.saved === 0
    ? ""
    : r.differences.length === 0
      ? `<div class="verdict ok"><strong>Exact</strong><span class="muted">All ${r.saved} numbers saved in this build reproduced by Path of Building ${esc(o.build.pobVersion)}.</span></div>`
      : `<div class="verdict warn"><strong>${r.differences.length} of ${r.saved} saved numbers differ</strong><span class="muted">The build was probably saved by a different Path of Building version. Every number here is ${esc(o.build.pobVersion)}'s.</span></div>`;
  const outdated = o.build.treeOutdated
    ? `<div class="verdict warn"><strong>Old passive tree</strong><span class="muted">This build uses tree ${esc(o.build.treeVersion)}; the newest is ${esc(o.build.latestTreeVersion)}. Numbers describe the older game version.</span></div>`
    : "";

  return `
    <div class="page-head"><div>
      <h1>Diagnosis</h1>
    </div></div>
    ${verdict}${outdated}
    <div class="tiles">
      ${o.minionDps && !dmg
        ? tile("Minion DPS", fmt(o.minionDps), "Your own skills deal none")
        : !dmg
          ? tile("Damage", "–", `None calculated for ${o.build.mainSkill ?? "the main skill"}`)
          : tile(full ? "Full DPS" : "Combined DPS", fmt(dmg), o.minionDps ? `Minions ${fmt(o.minionDps)}` : "Main skill")}
      ${tile("Total EHP", fmt(stat("Pools", "TotalEHP")), "Effective hit pool")}
      ${tile("Smallest max hit", smallest ? fmt(smallest.value) : "–", smallest ? `${smallest.label} damage` : "")}
      ${tile(es && es > (life ?? 0) ? "Energy shield" : "Life", fmt(es && es > (life ?? 0) ? es : life), es && life ? `Life ${fmt(life)} · ES ${fmt(es)}` : es ? "Energy shield only" : "No energy shield")}
    </div>
    ${renderDiagnosis()}
    ${o.warnings.length && state.diagnosis?.status === "error" ? `<div class="verdict warn"><strong>Path of Building warns</strong><span class="muted">${o.warnings.map(esc).join(" · ")}</span></div>` : ""}
    ${renderNext()}`;
}

// Where to go after the diagnosis, with what each page will show for this build.
function renderNext() {
  const o = state.overview;
  const conditions = o.assumptions.filter((a) => a.kind === "condition").length;
  const rows = [
    ["gear", "Gear", "Pick a slot: Path of Building measures what every stat that can roll there is worth to you, then opens a trade search ranked by it."],
    ["item", "Items", "Paste an item copied in game with Ctrl+C. Path of Building equips it in each slot it fits and shows exactly what changes."],
    ["plan", "Tree", "The best passive swaps for your build, same point count, each one recalculated. Respecs cost only gold."],
    ["realistic", "Conditions", conditions
      ? `Your numbers assume ${conditions} combat condition${conditions === 1 ? "" : "s"} (enemy Shocked, recently hit…). See what each is worth and keep only the ones you really sustain.`
      : "This build assumes no combat conditions, so its numbers are already the realistic ones."],
    ["stats", "Stats", "Every number Path of Building calculated, what they assume, and the gear mods it cannot read."],
  ];
  return `<div class="panel next">
    <div class="panel-head"><h2>Next</h2></div>
    <div class="panel-body">${rows.map(([view, title, text]) => `
      <button class="next-row" data-view="${view}"><span class="next-title">${title}</span><span class="muted">${text}</span></button>`).join("")}
    </div>
  </div>`;
}

// Everything PoB calculated and everything those numbers depend on.
function renderStats() {
  const o = state.overview;
  const conditions = o.assumptions.filter((a) => a.kind === "condition");
  const scenario = o.assumptions.filter((a) => a.kind === "scenario" && a.section !== "Quest Rewards");
  const quests = o.assumptions.filter((a) => a.section === "Quest Rewards");
  const gear = o.unsupported.filter((m) => !m.usable);
  const usables = o.unsupported.filter((m) => m.usable);
  return `
    <div class="page-head"><div>
      <h1>Stats</h1>
    </div></div>
    <div class="grid cols-2">
      <div class="panel">
        <div class="panel-head"><h2>Stats</h2><span class="meta">Path of Building ${esc(o.build.pobVersion)}</span></div>
        <div class="panel-body"><table class="kv">
          ${o.groups.map((g) => `<tr class="group"><td colspan="2" class="label">${esc(g.title)}</td></tr>` + g.rows.map((row) => `<tr><td class="muted">${esc(row.label)}</td><td title="${esc(row.exact)}">${fmt(row.value)}${/Resist/.test(row.stat) || /Chance/.test(row.stat) ? "%" : ""}</td></tr>`).join("")).join("")}
        </table></div>
      </div>
      <div class="stack">
        ${renderGameCompare(o)}
        ${renderAudit()}
        <div class="panel">
          <div class="panel-head"><h2>Assumed conditions</h2><span class="meta">${conditions.length ? `${conditions.length} · <button class="link" data-view="realistic">see what they are worth</button>` : "none"}</span></div>
          <div class="panel-body">${conditions.length ? assumptionList(conditions) : `<div class="muted">The build's numbers assume no combat conditions.</div>`}</div>
        </div>
        <div class="panel">
          <div class="panel-head"><h2>Fight simulated</h2></div>
          <div class="panel-body">${assumptionList(scenario)}${quests.length ? `<div class="faint" style="padding-top:8px">${quests.length} campaign rewards set</div>` : ""}</div>
        </div>
        <div class="panel">
          <div class="panel-head"><h2>Not counted</h2><span class="meta">mods Path of Building cannot read</span></div>
          <div class="panel-body">
            ${gear.length ? `<ul class="lines">${gear.map((m) => `<li><span class="slot">${esc(m.slot)}</span><span class="selectable">${esc(m.line)}<div class="item">${esc(m.item)}</div></span></li>`).join("")}</ul>` : `<div class="muted">Every gear mod is counted.</div>`}
            ${usables.length ? `<details><summary>${usables.length} charm and flask lines, which Path of Building does not model</summary><ul class="lines">${usables.map((m) => `<li><span class="slot">${esc(m.slot)}</span><span>${esc(m.line)}</span></li>`).join("")}</ul></details>` : ""}
          </div>
        </div>
      </div>
    </div>`;
}

// Proof that the what-if numbers are Path of Building's own.
function renderAudit() {
  const a = state.audit;
  let body;
  if (!a) {
    body = `<button class="btn small" data-action="audit">Check the maths</button>`;
  } else if (a.working) {
    body = `<div class="working"><span class="spinner"></span>Recalculating every what-if from an edited build file. About a minute.</div>`;
  } else if (a.error) {
    body = `<div class="error">${esc(a.error)}</div><button class="btn small" data-action="audit" style="margin-top:10px">Try again</button>`;
  } else {
    const checks = a.result.checks;
    const numbers = checks.reduce((n, c) => n + c.numbers.length, 0);
    const wrong = checks.flatMap((c) => c.numbers.filter((x) => !x.matches).map((x) => ({ what: c.what, ...x })));
    body = wrong.length
      ? `<div class="verdict warn"><strong>${wrong.length} of ${numbers} numbers differ</strong></div>
         <ul class="lines audit-off">${wrong.map((w) => `<li><span>${esc(w.what)}<div class="item">${esc(w.label)}: shown ${fmt(w.shown)}, from the file ${w.fresh == null ? "none" : fmt(w.fresh)}</div></span></li>`).join("")}</ul>`
      : `<div class="audit-ok"><strong class="pos">All ${numbers} numbers are exact</strong><span class="muted">${checks.length} what-ifs, each redone from an edited build file in a fresh Path of Building.</span></div>`;
    if (a.result.notSaveable.length) body += `<div class="faint audit-note">Not redone (no build file can switch ${a.result.notSaveable.length === 1 ? "it" : "them"} off): ${a.result.notSaveable.map(esc).join("; ")}</div>`;
  }
  return `<div class="panel">
    <div class="panel-head"><h2>Check the maths</h2><span class="meta">fixes, skill levels, conditions</span></div>
    <div class="panel-body">
      <p class="muted compare-intro">Each what-if written into a copy of the build and loaded in a fresh Path of Building. Every number must match.</p>
      ${body}
    </div>
  </div>`;
}

// The in-game character panel's numbers against Path of Building's.
function renderGameCompare(o) {
  const c = compareWithGame(o, state.game);
  const unit = (stat) => (/Resist/.test(stat) ? "%" : "");
  const result = (r) => {
    if (r.match == null) return "";
    if (r.match) return `<span class="pos">Same</span>`;
    const d = Math.round(r.diff);
    return `<span class="differs">${d > 0 ? "+" : "−"}${fmt(Math.abs(d))}${unit(r.stat)}</span>`;
  };
  const status = !c.entered ? "type what the game shows"
    : c.off ? `<span class="differs">${c.off} of ${c.entered} differ</span>` : `<span class="pos">${c.entered} of ${c.entered} match</span>`;
  return `<div class="panel">
    <div class="panel-head"><h2>Compare with the game</h2><span class="meta">${status}</span></div>
    <div class="panel-body">
      <p class="muted compare-intro">Type the numbers from your character panel in game (C).</p>
      <table class="kv compare">
        <tr class="head"><td></td><td>Path of Building</td><td>In game</td><td></td></tr>
        ${c.rows.map((r) => `<tr><td class="muted">${esc(r.label)}</td><td>${fmt(r.pob)}${unit(r.stat)}</td><td><input class="input" id="game-${r.stat}" value="${esc(state.game[r.stat] ?? "")}" inputmode="decimal" autocomplete="off" aria-label="${esc(r.label)} in game"></td><td class="result">${result(r)}</td></tr>`).join("")}
      </table>
      ${c.reasons.length ? `<div class="compare-why"><div class="label">What can explain it</div><ul>${c.reasons.map((x) => `<li>${esc(x)}</li>`).join("")}</ul></div>` : ""}
    </div>
  </div>`;
}

const GOALS = [["damage", "Damage"], ["survival", "Survival"], ["balanced", "Both"]];

function goalScore(share, goal) {
  if (goal === "damage") return share.damage;
  if (goal === "survival") return share.ehp + share.minHit;
  return share.damage + share.ehp + share.minHit;
}

function share(v) {
  if (Math.abs(v) < 0.005) return `<span class="faint">–</span>`;
  return `<span class="${v > 0 ? "pos" : "neg"}">${v > 0 ? "+" : "−"}${Math.abs(v).toFixed(2)}%</span>`;
}

// "What should I buy for this slot?"
function renderGear() {
  const g = state.gear;
  const t = state.trade;
  const head = `
    <div class="page-head"><div>
      <h1>Gear</h1>
    </div></div>`;
  if (!g) return head + (state.gearLoading ? loader("Reading your gear", "Path of Building lists what each slot wears.") : "");

  const settings = `
    <div class="panel" style="margin-bottom:16px"><div class="panel-body settings">
      <label class="field"><span class="field-label">League</span><input class="input" id="league" list="league-list" value="${esc(t.league)}" placeholder="${esc(defaultLeague() || "As on the trade site, e.g. Standard")}" spellcheck="false" autocomplete="off"></label>
      <datalist id="league-list">${(state.market.leagues ?? []).filter((l) => l.markets >= 20).map((l) => `<option value="${esc(l.name)}"></option>`).join("")}</datalist>
      <div class="field"><span class="field-label">Rank by</span><div class="seg">${GOALS.map(([v, l]) => `<button class="${t.goal === v ? "on" : ""}" data-trade-goal="${v}">${l}</button>`).join("")}</div></div>
      <label class="field"><span class="field-label">Max price</span><span class="price"><input class="input" id="max-price" value="${esc(t.maxPrice)}" placeholder="Any" inputmode="decimal">
        <select class="input" id="currency">${[["exalted", "Exalted"], ["divine", "Divine"], ["chaos", "Chaos"]].map(([v, l]) => `<option value="${v}" ${t.currency === v ? "selected" : ""}>${l}</option>`).join("")}</select></span></label>
    </div></div>`;

  // Art frames only when there is art (or it is still coming): with none
  // at all (offline), nine empty squares are noise.
  const frames = g.slots.some((s) => icons[iconName(s)] !== null);
  const slots = `<div class="slot-grid">${g.slots.map((s) => `
    <button class="slot-card ${g.selected === s.slot ? "on" : ""}" data-slot="${esc(s.slot)}" ${state.busy ? 'aria-disabled="true"' : ""}>
      ${iconImg(iconName(s), frames)}<span class="slot-text"><span class="slot-name">${esc(s.slot)}</span><span class="slot-item ${rarityClass(s.rarity)}">${esc(s.item.split(", ")[0])}</span><span class="slot-base">${esc(s.base)}</span></span>
    </button>`).join("")}</div>`;

  let detail = "";
  if (busyHere()) detail = renderBusy();
  else if (g.selected && g.values[g.selected]) detail = renderSlotValues(g.values[g.selected]);
  else detail = `<div class="panel empty">Pick a slot above. Measuring takes 10 to 30 seconds; switching between measured slots is instant.</div>`;
  return head + settings + slots + detail;
}

function renderSlotValues(v) {
  const t = state.trade;
  const rows = v.stats.slice().sort((a, b) => goalScore(b.share, t.goal) - goalScore(a.share, t.goal)).filter((s) => goalScore(s.share, t.goal) >= 0.05);
  const shown = rows.slice(0, 15);
  const w = v.wornItem;
  const worn = [["damage", w.damage], ["Total EHP", w.ehp], ["smallest max hit", w.minHit]]
    .filter(([, x]) => Math.abs(x) >= 0.05)
    .map(([l, x]) => `${x > 0 ? "+" : "−"}${Math.abs(x).toFixed(1)}% ${l}`);
  const sameBase = v.slot.tradeCategory.startsWith("weapon.") || v.slot.tradeCategory.startsWith("armour.");
  const table = (list) => `<table class="data stats-table">
    <tr><th>Stat, at a mid roll</th><th>Damage</th><th>Total EHP</th><th>Smallest max hit</th></tr>
    ${list.map((s) => `<tr><td>${esc(s.line)}${s.implicit ? ` <span class="faint">implicit</span>` : ""}</td><td>${share(s.share.damage)}</td><td>${share(s.share.ehp)}</td><td>${share(s.share.minHit)}</td></tr>`).join("")}
  </table>`;
  return `<div class="panel">
    <div class="panel-head"><h2>${esc(v.slot.slot)} <span class="faint" style="font-weight:400">${esc(v.slot.item)}</span></h2><span class="meta">${v.measured} stats measured</span></div>
    <div class="panel-body">
      <p class="muted" style="margin:0 0 14px">Your ${esc(v.slot.item.split(",")[0])} ${worn.length ? `adds ${worn.join(", ")}` : "adds nothing measurable"} compared with a blank ${esc(v.slot.base)}.</p>
      <div class="toolbar">
        <button class="btn primary" data-action="open-trade" ${rows.length ? "" : 'aria-disabled="true"'}>${state.gear.opened ? "Opened in your browser" : "Open trade search"}</button>
        <button class="btn" data-action="copy-trade" ${rows.length ? "" : 'aria-disabled="true"'}>${state.gear.copied ? "Link copied" : "Copy link"}</button>
        ${sameBase ? `<label class="check-label"><input type="checkbox" class="check" id="any-base" ${t.anyBase ? "checked" : ""}> Include other bases</label>` : ""}
      </div>
      <ol class="how">
        <li>The search lists items for sale, best for your build first. Its weighted sum is the estimated gain in percent, adding up each stat's value below.</li>
        <li>Copy an item you like (the trade site's copy button) and paste it into <button class="link accent" data-view="item">Items</button> for the exact result: stats measured alone can be worth more or less together.</li>
        ${sameBase && !t.anyBase ? `<li>Only ${esc(v.slot.base)} is searched: ${v.slot.tradeCategory.startsWith("weapon.") ? "a base's own damage is" : "a base's own defences are"} not in the weights, so other bases would rank wrongly.</li>` : ""}
      </ol>
      ${rows.length ? table(shown) : `<div class="muted">No stat that can roll here adds to ${t.goal === "damage" ? "damage" : t.goal === "survival" ? "survival" : "damage or survival"} for this build.</div>`}
      ${rows.length > shown.length ? `<details><summary>${rows.length - shown.length} more stats</summary>${table(rows.slice(shown.length))}</details>` : ""}
    </div>
  </div>`;
}

// "Is this item an upgrade?"
function renderItem() {
  const c = state.itemCheck;
  const head = `
    <div class="page-head"><div>
      <h1>Items</h1>
    </div></div>
    <div class="panel" style="margin-bottom:16px"><div class="panel-body" style="padding-top:14px">
      <textarea class="paste item-paste" id="item-paste" spellcheck="false" placeholder="Paste an item here" ${state.busy ? "disabled" : ""}>${esc(state.itemText)}</textarea>
      <div class="toolbar" style="margin-top:10px">
        <span class="faint">Ctrl+Enter to check</span>
        <span class="spacer"></span>
        <button class="btn primary" data-action="check-item" ${state.busy ? 'aria-disabled="true"' : ""}>Check item</button>
      </div>
    </div></div>`;
  if (busyHere()) return head + renderBusy();
  if (!c) return head;
  const unread = c.unread.length
    ? `<div class="verdict warn"><strong>Not counted</strong><span class="muted">Path of Building cannot read ${c.unread.length === 1 ? "this line" : "these lines"}, so no number includes ${c.unread.length === 1 ? "it" : "them"}: ${c.unread.map(esc).join(" · ")}</span></div>`
    : "";
  if (!c.slots.length) {
    return head + unread + `<div class="panel empty">${esc(c.item)} fits no slot this build uses: no equipment slot of its kind, and no allocated jewel socket that takes it. Weapon-swap slots are not checked.</div>`;
  }
  const verdicts = {
    better: ["Better", "pos", "More damage or survival, and less of neither."],
    worse: ["Worse", "neg", "Less damage or survival, and more of neither."],
    mixed: ["Trade-off", "warn", "Gains on one side, losses on the other."],
    same: ["No change", "faint", "Damage and Total EHP stay the same."],
  };
  const slots = c.slots.map((s) => {
    const [word, toneClass, meaning] = verdicts[s.verdict];
    return `<div class="panel slot-result">
      <div class="panel-head"><h2>${esc(s.label)} <span class="faint" style="font-weight:400">instead of ${esc(s.replaces ?? "nothing")}</span></h2><span class="verdict-word ${toneClass}" title="${esc(meaning)}">${word}</span></div>
      <div class="panel-body">
        <div class="tiles three">${s.headline.map((e) => `<div class="tile"><div class="label">${esc(e.label)}</div><div class="value">${fmt(e.after)}</div><div class="sub ${tone(e.change)}">${signed(e.change)} <span class="faint">from ${fmt(e.before)}</span></div></div>`).join("")}</div>
        ${s.newWarnings.length ? `<div class="item-warnings">${s.newWarnings.map((w) => `<div><span class="neg">Path of Building warns</span> ${esc(w)}</div>`).join("")}</div>` : ""}
        ${s.changes.length ? `<table class="kv changes">${s.changes.map((e) => `<tr><td class="muted">${esc(e.label)}</td><td>${e.percent ? `${fmt(e.before)}% → ${fmt(e.after)}%` : `${fmt(e.before)} → ${fmt(e.after)}`}</td><td class="change ${e.percent ? tone(e.after - e.before) : tone(e.change)}">${e.percent ? pointChange(e.after - e.before) : signed(e.change)}</td></tr>`).join("")}</table>` : ""}
      </div>
    </div>`;
  }).join("");
  return head + `<div class="item-head">${iconImg(checkedIconName(c), false)}<div class="item-name ${rarityClass(c.rarity)}">${esc(c.item)}</div></div>` + unread + `<div class="stack">${slots}</div>`;
}

function renderDiagnosis() {
  const d = state.diagnosis;
  if (!d) return "";
  const head = (meta) => `<div class="panel-head"><h2>What to fix</h2><span class="meta">${meta}</span></div>`;
  if (d.status === "running") {
    return `<div class="panel diagnosis">${head("checking")}<div class="panel-body inline-loader" data-key="run">
      ${SIGIL}<span class="muted">Path of Building is testing resistances, accuracy and its own warnings, recalculating the build in full for each fix.</span>
    </div></div>`;
  }
  if (d.status === "error") {
    return `<div class="panel diagnosis">${head("")}<div class="panel-body"><p class="muted" style="margin:0 0 10px">The diagnosis could not finish. Your numbers above and the other pages are not affected. Path of Building's warnings are listed below.</p><div class="error" style="margin:0">${esc(d.error)}</div></div></div>`;
  }
  const findings = d.result.findings;
  const count = (severity, one, many) => {
    const n = findings.filter((f) => f.severity === severity).length;
    return n ? `${n} ${n === 1 ? one : many}` : null;
  };
  const meta = [count("problem", "problem", "problems"), count("gain", "fix", "fixes"), count("note", "note", "notes")].filter(Boolean).join(" · ");
  return `<div class="panel diagnosis">${head(meta)}<div class="panel-body reveal" data-key="done">
    ${findings.length
      ? `<ol class="findings">${findings.map(finding).join("")}</ol>`
      : `<div class="muted">Nothing to fix. Path of Building finds no problems and no measurable gains.</div>`}
  </div></div>${renderLevels(d.result.levels)}`;
}

// What one more level of each kind of skill does to the build's damage.
function renderLevels(levels) {
  if (!levels.length) return "";
  return `<div class="panel levels">
    <div class="panel-head"><h2>One more skill level</h2><span class="meta">each measured by Path of Building</span></div>
    <div class="panel-body">
      <p class="muted intro">Damage from +1 to the level of each kind of skill.</p>
      <table class="data level-table">
        <tr><th>Mod</th><th>${esc(levels[0].damage.label)}</th></tr>${levels.map((l) => `
        <tr><td>${esc(l.line)}${l.newWarnings.length ? `<div class="level-warning">Path of Building warns: ${l.newWarnings.map(esc).join(" · ")}</div>` : ""}</td>
        <td class="${tone(l.damage.change)}">${signed(l.damage.change)}</td></tr>`).join("")}
      </table>
    </div>
  </div>`;
}

function finding(f) {
  const tag = { problem: "Problem", gain: "Fix", note: "Note" }[f.severity];
  const effects = f.effects.map((e) => e.percent
    ? `<span>${esc(e.label)} <span class="num">${fmt(e.before)}% → ${fmt(e.after)}%</span></span>`
    : `<span>${esc(e.label)} <span class="num">${fmt(e.before)} → ${fmt(e.after)}</span> <span class="${tone(e.change)}">${signed(e.change)}</span></span>`,
  ).join('<span class="sep">·</span>');
  return `<li class="finding is-${f.severity}">
    <span class="tag">${tag}</span>
    <div>
      <div class="title selectable">${esc(f.title)}</div>
      ${f.fix ? `<div class="fix">Needs <span class="selectable">${esc(f.fix)}</span>${f.severity === "gain" ? ` <span class="sep">·</span> <button class="link accent" data-view="item">Check an item that has it</button>` : ""}</div>` : ""}
      ${effects ? `<div class="effects">${effects}</div>` : ""}
      ${f.detail ? `<div class="detail">${esc(f.detail)}</div>` : ""}
    </div>
  </li>`;
}

function tile(label, value, sub) {
  return `<div class="tile"><div class="label">${esc(label)}</div><div class="value">${value}</div><div class="sub">${esc(sub)}</div></div>`;
}

function assumptionList(rows) {
  let section = null;
  const out = [];
  for (const a of rows) {
    if (a.section !== section) {
      section = a.section;
      out.push(`<div class="section-title">${esc(section)}</div>`);
    }
    out.push(`<div style="display:flex;justify-content:space-between;gap:16px;padding:3px 0"><span>${esc(a.label)}</span><span class="muted" style="text-align:right">${esc(oneLine(a.value))}</span></div>`);
  }
  return out.join("");
}

function renderRealistic() {
  const r = state.realistic;
  const stale = r && !sameSet(state.realisticKept, state.kept);
  const conditions = state.overview.assumptions.filter((a) => a.kind === "condition");
  const head = `
    <div class="page-head"><div>
      <h1>Conditions</h1>
    </div>
    ${!r || stale ? `<button class="btn primary" data-action="realistic" ${state.busy || !conditions.length ? 'aria-disabled="true"' : ""}>${r ? "Update with your ticks" : "Calculate"}</button>` : ""}</div>`;
  if (!conditions.length) return head + `<div class="panel empty">This build assumes no combat conditions, so its numbers already are the realistic ones.</div>`;
  if (!r) {
    if (busyHere()) return head;
    return head + `<div class="panel"><div class="panel-head"><h2>Conditions</h2><span class="meta">${conditions.length} assumed · tick what you sustain</span></div><div class="panel-body"><table class="data conds">${conditions.map((c) => `<tr class="${state.kept.has(c.var) ? "kept" : ""}"><td><label class="cond"><input type="checkbox" class="check" data-keep="${esc(c.var)}" ${state.kept.has(c.var) ? "checked" : ""}><span class="cond-text"><div>${esc(c.label)}</div><small>${condNote(c)}</small></span></label></td></tr>`).join("")}</table></div></div>`;
  }

  const columns = [["As configured", r.configured, 0], ["No conditions", r.floor, 1]];
  if (r.kept) columns.push(["Keeping yours", r.kept, 2]);
  const summary = `
    <div class="panel" style="margin-bottom:16px"><div class="panel-body" style="padding-top:12px">
      <table class="data">
        <tr><th></th>${columns.map(([t]) => `<th>${t}</th><th></th>`).join("")}</tr>
        ${r.metrics.map((m, i) => `<tr><td>${esc(m.label)}</td>${columns.map(([, values, col], c) => {
          const v = values[i];
          const type = m.key === "minHit" && r.minHitType[col] ? ` <span class="faint">${esc(r.minHitType[col])}</span>` : "";
          const ch = c === 0 ? "" : signed(pct(r.configured[i], v));
          return `<td class="big">${fmt(v)}${type}</td><td class="change ${c === 0 ? "" : tone(pct(r.configured[i], v))}">${ch}</td>`;
        }).join("")}</tr>`).join("")}
      </table>
      ${stale ? `<div class="note">Your ticks changed since this was calculated. Use “Update with your ticks” to see your realistic numbers.</div>` : ""}
    </div></div>`;

  const dmgIndex = r.metrics.findIndex((m) => m.damage);
  const magnitude = (c) => Math.max(...c.changes.map((v) => Math.abs(v)));
  const rows = r.conditions.slice().sort((a, b) => magnitude(b) - magnitude(a));
  const moving = rows.filter((c) => magnitude(c) >= 0.05);
  const inert = rows.filter((c) => magnitude(c) < 0.05);
  const maxDmg = Math.max(1, ...moving.map((c) => Math.abs(c.changes[dmgIndex] ?? 0)));

  const table = `
    <div class="panel">
      <div class="panel-head"><h2>What each condition is worth</h2><span class="meta">conditions overlap, so rows don't add up</span></div>
      <div class="panel-body">
        <table class="data conds">
          <tr><th>Keep</th><th></th>${r.metrics.map((m) => `<th>${esc(m.label)}</th>`).join("")}</tr>
          ${moving.map((c) => {
            const a = c.condition;
            const kept = state.kept.has(a.var);
            const d = c.changes[dmgIndex] ?? 0;
            return `<tr class="${kept ? "kept" : ""}">
              <td><label class="cond"><input type="checkbox" class="check" data-keep="${esc(a.var)}" ${kept ? "checked" : ""}><span class="cond-text"><div title="${esc(a.label)}">${esc(a.label)}</div><small>${condNote(a)}</small></span></label></td>
              <td>${dmgIndex >= 0 ? `<div class="bar"><i class="${d > 0 ? "up" : ""}" style="width:${((Math.abs(d) / maxDmg) * 100).toFixed(1)}%"></i></div>` : ""}</td>
              ${c.changes.map((v) => `<td class="${tone(v)}">${signed(v)}</td>`).join("")}
            </tr>`;
          }).join("")}
        </table>
        ${inert.length ? `<details><summary>${inert.length} conditions change none of these numbers</summary><div class="muted" style="padding:6px 0 0">${inert.map((c) => esc(c.condition.label)).join(" · ")}</div></details>` : ""}
      </div>
    </div>
    ${r.scenario.length ? `<div class="note">Fight simulated, kept as configured: ${r.scenario.map((a) => `${esc(a.label)} ${esc(oneLine(a.value))}`).join(" · ")}</div>` : ""}`;
  return head + summary + table;
}

// "Section · value", without repeating the label or a plain "yes".
function condNote(a) {
  const parts = [];
  if (a.section !== a.label) parts.push(esc(a.section));
  if (a.value !== "yes") parts.push(esc(oneLine(a.value)));
  // Cleared, PoB counts its own default number rather than none.
  if (a.fallback != null) parts.push(`switched off, Path of Building counts ${esc(a.fallback)}`);
  return parts.join(" · ");
}

function renderPlan() {
  const p = state.plan;
  // A build whose main skill PoB gives no damage can only be planned for survival.
  const hasDamage = (stat("Offence", "FullDPS") || stat("Offence", "CombinedDPS") || 0) > 0;
  if (!hasDamage && state.goal === "damage") state.goal = "survival";
  const keptCount = state.kept.size;
  const total = state.overview.assumptions.filter((a) => a.kind === "condition").length;
  const head = `
    <div class="page-head"><div>
      <h1>Tree</h1>
    </div></div>
    <div class="panel toolbar-panel"><div class="toolbar">
      <span class="field-label">Goal</span>
      <div class="seg">${[["damage", "Damage"], ["survival", "Survival"]].map(([v, l]) => {
        const off = v === "damage" && !hasDamage;
        return `<button class="${state.goal === v ? "on" : ""}" data-goal="${v}" ${off ? 'aria-disabled="true" title="Path of Building calculates no damage for this build\'s main skill"' : ""}>${l}</button>`;
      }).join("")}</div>
      <span class="field-label" style="margin-left:8px">${state.goal === "damage" ? "Survival" : "Damage"} loss allowed</span>
      <div class="seg">${[[0, "None"], [5, "5%"], [null, "Any"]].map(([v, l]) => `<button class="${state.maxLoss === v ? "on" : ""}" data-loss="${v ?? "any"}">${l}</button>`).join("")}</div>
      <span class="field-label" style="margin-left:8px">Steps</span>
      <div class="seg">${[3, 5, 8].map((n) => `<button class="${state.steps === n ? "on" : ""}" data-steps="${n}">${n}</button>`).join("")}</div>
      <span class="spacer"></span>
      <span class="faint">${total ? `${keptCount} of ${total} conditions kept · <button class="link" data-view="realistic">change</button>` : ""}</span>
      <button class="btn primary" data-action="plan" ${state.busy ? 'aria-disabled="true"' : ""}>${p ? "Rebuild plan" : "Build plan"}</button>
    </div>
    </div>`;

  if (busyHere()) {
    const b = state.busy;
    return head + `<div class="panel progress plan-progress" data-key="busy">
      <div class="progress-top">${SIGIL}<div class="phase"><strong>${esc(b.detail || "Starting")}</strong><span class="muted">${b.progress == null ? "" : `${Math.round(b.progress * 100)}% of the plan`}</span></div><button class="btn small" data-action="cancel">Stop after this step</button></div>
      <div class="track ${b.progress == null ? "indeterminate" : ""}"><i style="${b.progress == null ? "" : `width:${(b.progress * 100).toFixed(1)}%`}"></i></div>
      <div class="note" style="margin-top:12px">Every candidate is screened with Path of Building's own calculator, then the best swaps are applied to your tree and fully recalculated. About 10 to 20 seconds per step.</div>
    </div>`;
  }
  if (!p) {
    return head + `<div class="panel empty">${total && !keptCount ? "No conditions kept: nodes that need one (an enemy Shocked, say) will count as worth nothing. Tick what you sustain under Conditions first, or build the plan as is." : "Build the plan to see the best passive swaps for your build."}</div>`;
  }

  const label = p.usesFullDps ? "Full DPS" : "DPS";
  const end = p.steps.length ? p.steps[p.steps.length - 1].after : p.start;
  const dStart = damage(p, p.start);
  const dEnd = damage(p, end);
  // A build PoB gives no damage has no damage column to show.
  const dealsDamage = dStart > 0 || dEnd > 0;
  const summary = p.steps.length
    ? `<div class="summary ${dealsDamage ? "" : "two"}">
        ${dealsDamage ? `<div class="tile"><div class="label">${label}, realistic</div><div class="value">${fmt(dStart)} <span class="faint" style="font-weight:400">→</span> ${fmt(dEnd)}</div><div class="sub ${tone(pct(dStart, dEnd))}">${signed(pct(dStart, dEnd))} after ${p.steps.length} steps</div></div>` : ""}
        <div class="tile"><div class="label">Total EHP</div><div class="value">${fmt(end.ehp)}</div><div class="sub ${tone(pct(p.start.ehp, end.ehp))}">${signed(pct(p.start.ehp, end.ehp))}</div></div>
        <div class="tile"><div class="label">Smallest max hit</div><div class="value">${fmt(end.minHit)}</div><div class="sub ${tone(pct(p.start.minHit, end.minHit))}">${signed(pct(p.start.minHit, end.minHit))}</div></div>
      </div>`
    : `<div class="panel empty">No point-neutral swap within reach improves your ${p.goal} by 0.1% or more${p.maxOtherLoss != null ? ` without costing ${p.goal === "damage" ? "survival" : "damage"} beyond the limit you set` : ""}.</div>`;

  const steps = p.steps.map((s, i) => `
    <div class="panel step">
      <div class="n">${i + 1}</div>
      <div class="moves">
        <div class="move"><span class="verb take">Take</span><div class="chips">${chips(s.take, "")}</div></div>
        <div class="move"><span class="verb drop">Drop</span><div class="chips">${chips(s.drop, "drop")}</div></div>
      </div>
      <div class="deltas ${dealsDamage ? "" : "two"}">
        ${dealsDamage ? delta(label, pct(damage(p, s.before), damage(p, s.after))) : ""}
        ${delta("EHP", pct(s.before.ehp, s.after.ehp))}
        ${delta("Min hit", pct(s.before.minHit, s.after.minHit))}
      </div>
    </div>`).join("");

  const footer = p.steps.length ? `
    <div class="toolbar" style="margin-top:16px">
      <button class="btn" data-action="copy">${state.copied ? "Copied" : "Copy PoB code of the final tree"}</button>
      <span class="faint">Import it in Path of Building to check every number.</span>
    </div>
    <div class="note">
      Each step was applied to your tree and fully recalculated by Path of Building, then reloaded fresh, as importing it would. No step spends extra points or raises a Path of Building warning.
      ${!dealsDamage ? " Path of Building calculates no damage for this build's main skill, so only survival is shown." : p.maxOtherLoss === 0 ? ` ${p.goal === "damage" ? "Survival" : "Damage"} never drops below where it started.` : p.maxOtherLoss == null ? ` Any ${p.goal === "damage" ? "survival" : "damage"} loss was allowed.` : ` ${p.goal === "damage" ? "Survival" : "Damage"} stays within ${p.maxOtherLoss}% of where it started.`}
      ${p.keptConditions < p.totalConditions ? ` Judged without the ${p.totalConditions - p.keptConditions} conditions you did not keep.` : ""}
      New path attribute nodes use Path of Building's default attribute; pick what you need in game.
      ${p.cancelled ? " Stopped early on request." : ""}
    </div>` : "";
  return head + summary + `<div class="steps">${steps}</div>` + footer;
}

function chips(nodes, kind) {
  const named = nodes.filter((n) => n.kind === "Notable" || n.kind === "Keystone").map((n) => n.name).sort();
  const small = new Map();
  for (const n of nodes.filter((n) => n.kind !== "Notable" && n.kind !== "Keystone")) {
    const text = n.stats.length ? n.stats.join(", ") : n.name;
    small.set(text, (small.get(text) ?? 0) + 1);
  }
  return [
    ...named.map((name) => `<span class="chip named ${kind}">${esc(name)}</span>`),
    ...[...small].map(([text, count]) => `<span class="chip ${kind}">${count > 1 ? `${count}× ` : ""}${esc(text)}</span>`),
  ].join("") || `<span class="faint">nothing</span>`;
}

function delta(label, change) {
  return `<div class="delta"><div class="label">${esc(label)}</div><div class="v ${tone(change)}">${signed(change)}</div></div>`;
}

// ---------------------------------------------------------------- events

// Window buttons. Close goes through the window's close request, so
// "Close to tray" in Settings still decides what it does.
document.addEventListener("click", (event) => {
  const button = event.target.closest("[data-win]");
  if (!button) return;
  const run = { minimize: () => appWindow.minimize(), maximize: () => appWindow.toggleMaximize(), close: () => appWindow.close() }[button.dataset.win];
  run?.().catch(() => {});
});
async function syncMaximized() {
  const maximized = await appWindow.isMaximized().catch(() => state.maximized);
  if (maximized !== state.maximized) { state.maximized = maximized; render(); }
}
appWindow.onResized(syncMaximized);

document.addEventListener("click", async (event) => {
  const target = event.target.closest("[data-action],[data-view],[data-goal],[data-steps],[data-loss],[data-slot],[data-trade-goal],[data-open],[data-ask],[data-market-mode],[data-market-sort],[data-saved],[data-forget],[data-pob]");
  if (!target || target.getAttribute("aria-disabled") === "true") return;
  if (state.palette.open && target.closest(".palette")) state.palette.open = false;
  if (target.dataset.view) {
    state.view = target.dataset.view;
    state.copied = false;
    state.error = null;
    render();
    document.querySelector(".main")?.scrollTo(0, 0);
    if (state.view === "gear") openGear();
    if (state.view === "market" && !state.market.data && !state.market.loading) loadMarket();
    if (state.view === "profit") openProfit();
    if (state.view === "campaign") loadCampaign();
    if (state.view === "home") refreshSaved();
    // Hotkeys are registered just after start: ask again what was taken.
    if (state.view === "overlay") invoke("app_info").then((info) => { state.app = info; render(); }).catch(() => {});
    // What each condition is worth is the page's answer: calculate it on
    // the first visit rather than wait for a click.
    if (state.view === "realistic" && !state.realistic && !state.busy
        && state.overview.assumptions.some((a) => a.kind === "condition")) runRealistic();
    return;
  }
  if (target.dataset.saved) { openSaved(target.dataset.saved); return; }
  if (target.dataset.pob) { openPob(target.dataset.pob); return; }
  if (target.dataset.forget) { forgetSaved(target.dataset.forget); return; }
  if (target.dataset.ask) { askQuestion(target.dataset.ask); return; }
  if (target.dataset.marketMode) { setMarketMode(target.dataset.marketMode); return; }
  if (target.dataset.marketSort) { state.market.sort = target.dataset.marketSort; render(); return; }
  if (target.dataset.goal) { state.goal = target.dataset.goal; render(); return; }
  if (target.dataset.slot) { measureSlot(target.dataset.slot); return; }
  if (target.dataset.open) {
    invoke("open_link", { url: target.dataset.open }).catch((err) => { state.error = String(err); render(); });
    return;
  }
  if (target.dataset.tradeGoal) { state.trade.goal = target.dataset.tradeGoal; tradeChanged(); render(); return; }
  if (target.dataset.steps) { state.steps = Number(target.dataset.steps); render(); return; }
  if (target.dataset.loss) { state.maxLoss = target.dataset.loss === "any" ? null : Number(target.dataset.loss); render(); return; }
  switch (target.dataset.action) {
    case "install": return installEngine();
    case "update": return installUpdate();
    case "load": {
      const input = document.getElementById("paste").value.trim();
      if (input) return loadBuild(input);
      return;
    }
    case "reset": return resetBuild();
    case "reload": return openPob(state.source.path);
    case "home-all": state.homeAll = true; render(); return;
    case "hide-changes": state.changes = null; render(); return;
    case "copy-search":
      await navigator.clipboard.writeText(state.brief.result.search.text);
      state.searchCopied = true;
      render();
      setTimeout(() => { state.searchCopied = false; render(); }, 2000);
      return;
    case "overlay-switch": setOverlayOn(!state.overlayOn); return;
    case "set-shortcut": return changeSetting("set_shortcut", { kind: target.dataset.kind, on: !state.settings?.[target.dataset.kind] });
    case "set-tray": return changeSetting("set_close_to_tray", { on: !state.settings?.closeToTray });
    case "check-update": return checkNow();
    case "palette": return openPalette(true);
    case "palette-close": return openPalette(false);
    case "capture-key":
      return captureKey(state.keyCapture === target.dataset.which ? null : target.dataset.which);
    case "open-data": return invoke("open_data_folder").catch((err) => { state.error = String(err); render(); });
    case "offer-add":
      await changeSetting("set_shortcut", { kind: "startMenu", on: true });
      return changeSetting("shortcuts_offered");
    case "offer-skip": return changeSetting("shortcuts_offered");
    case "overlay-preview": window.__TAURI__.event.emitTo("overlay", "overlay-toggle"); return;
    case "example": return loadExample();
    case "ask": return askQuestion(document.getElementById("ask-input")?.value ?? "");
    case "stop-answer":
      target.textContent = "Stopping…";
      target.setAttribute("aria-disabled", "true");
      return invoke("stop_answer");
    case "new-conversation": return newConversation();
    case "market-retry": state.market.data = state.market.mode === "start" ? state.market.data : null; state.market.now = null; return loadMarket();
    case "market-all": state.market.all = true; render(); return;
    case "to-start": state.view = "home"; state.error = null; render(); refreshSaved(); return;
    case "save-key": return saveKey();
    case "remove-key": return removeKey();
    case "realistic": return runRealistic();
    case "check-item": return checkItem();
    case "transplant": return runTransplant();
    case "p-start": return profitStart();
    case "route-start": return routeCall("route_start", { id: target.dataset.id });
    case "route-stop": return routeCall("route_stop");
    case "route-next": return routeCall("route_next");
    case "route-back": return routeCall("route_back");
    case "route-remove": return routeCall("route_remove", { id: target.dataset.id });
    case "route-confirm": return routeCall("route_confirm", { step: Number(target.dataset.step) });
    case "route-import": {
      const done = await routeCall("route_import", { text: state.campaign.draft });
      if (done) { state.campaign.draft = ""; render(); }
      return;
    }
    case "p-pick": state.profit.strategy = target.dataset.name; render(); return;
    case "p-pause": return profitCall("journal_pause", { pause: true });
    case "p-resume": return profitCall("journal_pause", { pause: false });
    case "p-end": return profitEnd();
    case "p-discard": return profitCall("journal_discard");
    case "p-decide": return profitDecide();
    case "p-forget-session": return profitCall("journal_forget_session", { id: Number(target.dataset.id) });
    case "p-forget-decision": return profitCall("journal_forget_decision", { id: Number(target.dataset.id) });
    case "p-log-save": return profitCall("journal_set_log", { path: state.profit.logPath || null });
    case "p-log-auto": state.profit.logPath = ""; return profitCall("journal_set_log", { path: null });
    case "audit": return runAudit();
    case "open-trade": return openTrade();
    case "copy-trade": return copyTrade();
    case "plan": return runPlan();
    case "cancel":
      target.textContent = "Stopping…";
      target.setAttribute("aria-disabled", "true");
      return invoke("cancel_plan");
    case "copy":
      await navigator.clipboard.writeText(state.plan.code);
      state.copied = true;
      render();
      return;
  }
});

document.addEventListener("input", (event) => {
  const id = event.target.id;
  if (id === "item-paste") state.itemText = event.target.value;
  if (id === "transplant-paste") { state.transplant.draft = event.target.value; return; }
  const PROFIT_FIELDS = { "p-strategy": "strategy", "p-div": "div", "p-ex": "ex", "p-end-div": "endDiv", "p-end-ex": "endEx", "p-what": "what", "p-spent": "spent", "p-got": "got", "p-log": "logPath" };
  if (PROFIT_FIELDS[id]) { state.profit[PROFIT_FIELDS[id]] = event.target.value; if (/div|ex/i.test(id)) render(); return; }
  if (id === "route-draft") { state.campaign.draft = event.target.value; return; }
  if (id.startsWith("game-")) { state.game[id.slice(5)] = event.target.value; render(); return; }
  if (id === "paste") state.pasteDraft = event.target.value;
  if (id === "palette-q") { state.palette.q = event.target.value; state.palette.at = 0; render(); return; }
  if (id === "home-filter") { state.homeFilter = event.target.value; render(); return; }
  if (id === "ask-input") state.ask.draft = event.target.value;
  if (id === "market-filter") { state.market.filter = event.target.value; render(); return; }
  if (id === "api-key") state.ask.keyDraft = event.target.value;
  if (id === "league" || id === "max-price") {
    state.trade[id === "league" ? "league" : "maxPrice"] = event.target.value;
    tradeChanged();
  }
});

// The clear button of a search field sends "search", not always "input".
document.addEventListener("search", (event) => {
  if (event.target.id === "home-filter") { state.homeFilter = event.target.value; render(); }
  if (event.target.id === "market-filter") { state.market.filter = event.target.value; render(); }
});

document.addEventListener("change", (event) => {
  if (event.target.id === "market-league") { state.market.league = event.target.value; state.market.mode = "now"; state.market.now = null; loadMarket(); return; }
  if (event.target.id === "p-kind") { state.profit.kind = event.target.value; return; }
  if (event.target.dataset.setup) { state.setup[event.target.dataset.setup] = event.target.checked; render(); return; }
  if (event.target.id === "market-day") { state.market.day = Number(event.target.value); loadMarket(); return; }
  if (event.target.id === "ask-model") {
    state.ask.model = event.target.value;
    saveModel();
    return;
  }
  if (event.target.id === "currency" || event.target.id === "any-base") {
    if (event.target.id === "currency") state.trade.currency = event.target.value;
    else state.trade.anyBase = event.target.checked;
    tradeChanged();
    render();
    return;
  }
  const box = event.target.closest("[data-keep]");
  if (!box) return;
  if (box.checked) state.kept.add(box.dataset.keep);
  else state.kept.delete(box.dataset.keep);
  render();
});

// Starts or stops listening for a route key. The app lets go of the keys
// meanwhile, so the one pressed reaches the page.
function captureKey(which) {
  if (!!which !== !!state.keyCapture) invoke("pause_route_keys", { paused: !!which }).catch(() => {});
  state.keyCapture = which;
  if (which) state.keyError = null;
  render();
}

document.addEventListener("pointermove", (event) => {
  const item = event.target.closest?.(".pal-item");
  if (item && Number(item.dataset.at) !== state.palette.at) {
    state.palette.at = Number(item.dataset.at);
    render();
  }
});

// Saves the route key being chosen in Settings.
async function chooseRouteKey(key) {
  const which = state.keyCapture;
  if (!which) return;
  try {
    state.settings = await invoke("set_route_key", { which, key });
    state.keyError = null;
    loadCampaign();
  } catch (err) {
    state.keyError = String(err);
  }
  captureKey(null);
}

// While a route key is being chosen, a mouse side button is taken as the
// key; any other click elsewhere stops listening.
document.addEventListener("pointerdown", (event) => {
  if (!state.keyCapture) return;
  const button = mouseKeyFromEvent(event);
  if (button) {
    event.preventDefault();
    event.stopImmediatePropagation();
    chooseRouteKey(button);
    return;
  }
  if (!event.target.closest('[data-action="capture-key"]')) captureKey(null);
}, true);

// On Windows the mouse hook reports a side button pressed while a key is
// being chosen, wherever the pointer is.
listen("side-button", (event) => chooseRouteKey(event.payload));

// The side buttons never go back or forward in the app's own history.
for (const type of ["mouseup", "auxclick"]) {
  document.addEventListener(type, (event) => { if (mouseKeyFromEvent(event)) event.preventDefault(); }, true);
}

// A route key being chosen in Settings takes the next key press.
document.addEventListener("keydown", async (event) => {
  if (!state.keyCapture) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (event.key === "Escape") { captureKey(null); return; }
  const key = keyFromEvent(event);
  if (key) chooseRouteKey(key);
}, true);

document.addEventListener("keydown", (event) => {
  // Ctrl+, : Settings, from anywhere once Path of Building is set up.
  if ((event.ctrlKey || event.metaKey) && event.key === "," && state.engine?.installed) {
    event.preventDefault();
    state.view = "settings";
    state.error = null;
    render();
    return;
  }
  // Ctrl+K: the command bar.
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault();
    openPalette(!state.palette.open);
    return;
  }
  if (state.palette.open) {
    if (event.key === "Escape") { event.preventDefault(); openPalette(false); return; }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const n = paletteItems().length;
      if (n) state.palette.at = (state.palette.at + (event.key === "ArrowDown" ? 1 : n - 1)) % n;
      render();
      document.querySelector(".pal-item.on")?.scrollIntoView({ block: "nearest" });
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      document.querySelector(".pal-item.on")?.click();
      return;
    }
  }
  // Ctrl+1 to Ctrl+9: the rail's pages, top to bottom.
  if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && /^[1-9]$/.test(event.key)) {
    const page = document.querySelectorAll(".rail [data-view]:not([data-view=home]):not([data-view=settings])")[Number(event.key) - 1];
    if (page && state.engine?.installed) {
      event.preventDefault();
      page.click();
    }
    return;
  }
  if (event.key === "Enter" && event.target.id === "paste") {
    document.querySelector('[data-action="load"]')?.click();
  }
  if (event.key === "Enter" && !event.shiftKey && event.target.id === "ask-input") {
    event.preventDefault();
    askQuestion(event.target.value);
  }
  if (event.key === "Enter" && event.target.id === "api-key") saveKey();
  if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && event.target.id === "item-paste") {
    document.querySelector('[data-action="check-item"]')?.click();
  }
});

// Back from Path of Building with a newly saved build: list it.
// On the home screen, pasting anywhere outside a text field opens what was
// pasted: a build code or link.
document.addEventListener("paste", (event) => {
  if (currentView() !== "home" || state.palette.open || state.busy || !state.engine?.installed) return;
  const t = event.target;
  if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA")) return;
  const text = event.clipboardData?.getData("text")?.trim();
  if (!text) return;
  event.preventDefault();
  state.pasteDraft = text;
  loadBuild(text);
});

// Back from Path of Building: list a newly saved build, or offer to reload
// the open one if it was saved again.
window.addEventListener("focus", () => {
  if (!state.overview && !state.busy) refreshSaved();
  else checkSavedAgain();
});
// Focus events are not always sent (the window can stay focused while PoB
// is on another screen): also look every few seconds. One file time read.
setInterval(checkSavedAgain, 5000);

// A running session: the clock in the sidebar and on Profit moves, and the
// areas from the game log come in, without the player doing anything.
setInterval(() => {
  const active = state.profit.report?.active;
  if (!active) return;
  if (state.view === "profit") refreshProfit();
  else if (!active.paused) render();
}, 15000);

refreshEngine().catch((err) => { state.error = String(err); render(); });
refreshProfit();
loadSettings();
loadCampaign();
listen("route", (event) => {
  state.campaign.view = event.payload;
  state.campaign.at = Date.now();
  render();
});
// The run's clock ticks on the Campaign page and in the sidebar.
setInterval(() => {
  const run = state.campaign.view?.run;
  if (run && run.finished == null) render();
}, 1000);
refreshAsk().catch(() => {});
invoke("set_overlay", { on: state.overlayOn }).catch(() => {});
refreshSaved();
checkForUpdate().catch(() => {});
render();
syncMaximized();
