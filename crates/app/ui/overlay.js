// The in-game overlay. It draws nothing until there is something to show:
// the verdict on an item the player copied with Ctrl+C in game, and the
// build card, shown and hidden with the hotkey. Every number is PoB's, from
// the open build.

import { esc, fmt, signed, tone, clock, clockDelta, keyLabel } from "./lib/format.js";
import { morphChildren } from "./lib/morph.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

/// How long an item verdict stays up once in.
const ITEM_SECONDS = 15;

const state = {
  item: null,       // { status: "checking" | "done" | "failed", ... }
  itemSeq: 0,       // which copy the card is for
  showBuild: false,
  build: null,      // the overlay_build command's answer
  icons: {},        // art by item or base name: data URL, or null for none
  search: null,     // the search hotkey's result: { status: "copied" | "failed", ... }
  searchSeq: 0,
  route: null,      // route::View: the campaign route run, when one is going
  routeAt: 0,       // Date.now() when it came, for the clock
};

// ---------------------------------------------------------------- data

const VERDICTS = {
  better: ["Upgrade", "pos"],
  worse: ["Downgrade", "neg"],
  mixed: ["Trade-off", "warn"],
  same: ["No change", "faint"],
};

// "Full DPS" → "DPS", "Total EHP" → "EHP", "Smallest max hit" → "Max hit".
function short(label) {
  return label.replace(/^(Full|Combined) /, "").replace(/^Total /, "").replace(/^Smallest max hit$/, "Max hit");
}

// Large numbers kept readable at a glance: 11.9M, 46.8k.
function compact(v) {
  if (v == null || !Number.isFinite(v)) return "–";
  const a = Math.abs(v);
  if (a >= 1e6) return `${(v / 1e6).toFixed(a >= 1e8 ? 0 : 1)}M`;
  if (a >= 1e4) return `${(v / 1e3).toFixed(a >= 1e5 ? 0 : 1)}k`;
  return fmt(v);
}

function rarityClass(rarity) {
  const r = String(rarity ?? "").toLowerCase();
  return ["normal", "magic", "rare", "unique"].includes(r) ? `rarity-${r}` : "";
}

// "Name, Base" for named items: a unique's art goes by its name, others by base.
function artName(name, rarity) {
  const parts = String(name).split(", ");
  return String(rarity).toLowerCase() === "unique" ? parts[0] : parts[parts.length - 1];
}

async function loadIcon(name) {
  if (!name || name in state.icons) return;
  state.icons[name] = undefined;
  const found = await invoke("item_icons", { names: [name] }).catch(() => ({}));
  state.icons[name] = found[name] ?? null;
  render();
}

function stat(overview, key) {
  for (const g of overview.groups) for (const r of g.rows) if (r.stat === key) return r.value;
  return null;
}

// ---------------------------------------------------------------- views

function itemCard() {
  const it = state.item;
  if (!it) return "";
  const name = it.status === "done" ? it.check.item : it.name;
  const rarity = it.status === "done" ? it.check.rarity : it.rarity;
  const [title, ...rest] = String(name).split(", ");
  const art = state.icons[artName(name, rarity)];
  const top = `<div class="top">
      ${art === null ? "" : `<span class="icon">${art ? `<img src="${art}" alt="">` : ""}</span>`}
      <div><div class="name ${rarityClass(rarity)}">${esc(title)}</div><div class="sub">${esc(rest.join(", ") || rarity)}</div></div>
    </div>`;
  let body = "";
  if (it.status === "checking") {
    body = `<div class="working"><span class="spinner"></span>Checking against your build</div>`;
  } else if (it.status === "failed") {
    body = `<div class="note">${esc(it.error)}</div>`;
  } else if (!it.check.slots.length) {
    body = `<div class="note">It fits no slot this build uses.</div>`;
  } else {
    body = it.check.slots.map((s) => {
      const [word, cls] = VERDICTS[s.verdict] ?? [s.verdict, ""];
      return `<div class="slot">
        <div class="slot-head"><span class="where"><b>${esc(s.label)}</b> · ${esc(s.replaces ?? "empty")}</span><span class="verdict ${cls}">${word}</span></div>
        <div class="deltas">${s.headline.map((e) => `<div class="delta"><span>${esc(short(e.label))}</span><b class="${tone(e.change)}">${signed(e.change)}</b></div>`).join("")}</div>
        ${s.newWarnings.length ? `<div class="note"><span class="warn">PoB warns:</span> ${s.newWarnings.map(esc).join(" · ")}</div>` : ""}
      </div>`;
    }).join("");
    const unread = it.check.unread.length;
    if (unread) body += `<div class="note">${unread} ${unread === 1 ? "line" : "lines"} Path of Building cannot read ${unread === 1 ? "is" : "are"} not counted.</div>`;
  }
  return `<div class="card item" data-key="item-${state.itemSeq}">${top}${body}</div>`;
}

function buildCard() {
  if (!state.showBuild) return "";
  const b = state.build;
  if (!b) {
    return `<div class="card" data-key="build-none"><div class="build-head"><div class="title">No build open</div><span class="key">Ctrl Shift D</span></div>
      <div class="note">Open a build in Mirrorbound to see it here.</div></div>`;
  }
  const o = b.overview;
  const id = o.build;
  const full = stat(o, "FullDPS");
  const dps = full > 0 ? full : (stat(o, "CombinedDPS") ?? 0) + (o.minionDps ?? 0);
  const hits = (o.groups.find((g) => g.title === "Largest hit survived")?.rows ?? [])
    .filter((h) => Number.isFinite(h.value))
    .sort((a, c) => a.value - c.value);
  const weak = hits[0];
  const res = (o.groups.find((g) => g.title === "Resistances")?.rows ?? []);
  const steps = (b.brief?.steps ?? []).slice(0, 3);
  return `<div class="card build" data-key="build">
    <div class="build-head">
      <div><div class="title">${esc(id.ascendancy ?? id.class)}</div><div class="sub">Level ${esc(id.level ?? "–")}${id.mainSkill ? ` · ${esc(id.mainSkill)}` : ""}</div></div>
      <span class="key">Ctrl Shift D</span>
    </div>
    <div class="stats">
      <div class="stat"><span>${full > 0 ? "Full DPS" : "DPS"}</span><b>${dps > 0 ? compact(dps) : "–"}</b></div>
      <div class="stat"><span>Total EHP</span><b>${compact(stat(o, "TotalEHP"))}</b></div>
      <div class="stat"><span>Smallest max hit</span><b>${weak ? compact(weak.value) : "–"}</b>${weak ? `<i>${esc(weak.label)}</i>` : ""}</div>
    </div>
    ${res.length ? `<div class="res">${res.map((r) => `<div><span>${esc(r.label)}</span><b class="${b.belowMax.includes(r.label) ? "warn" : ""}">${fmt(r.value)}%</b></div>`).join("")}</div>` : ""}
    ${steps.length ? `<div class="next"><div class="label">Next</div><ol>${steps.map((s, i) => `<li><span>${i + 1}</span><span>${esc(s.title)}</span></li>`).join("")}</ol></div>`
      : b.brief ? "" : `<div class="next"><div class="working"><span class="spinner"></span>Working out the plan</div></div>`}
  </div>`;
}

// After the search hotkey: what was copied and how to use it.
function searchCard() {
  const s = state.search;
  if (!s) return "";
  const body = s.status === "copied"
    ? `<div class="search-text">${esc(s.search.text)}</div>
       <div class="note">Highlights ${esc(s.search.finds.join(", "))}. Press Ctrl+V in a vendor or stash search.</div>`
    : `<div class="note">${esc(s.error)}</div>`;
  return `<div class="card" data-key="search-${state.searchSeq}">
    <div class="build-head"><div class="title">${s.status === "copied" ? "Search copied" : "No search"}</div><span class="key">Ctrl Shift F</span></div>
    ${body}
  </div>`;
}

// The campaign route: what to do now, what comes next, the run's clock.
function routeCard() {
  const run = state.route?.run;
  if (!run) return "";
  const steps = run.route.steps;
  const elapsed = run.finished ?? run.elapsed + Math.floor((Date.now() - state.routeAt) / 1000);
  // Ahead or behind the best run, at the last step ended.
  const last = run.done.reduce((l, d, i) => (d != null ? i : l), -1);
  const delta = run.best && last >= 0 ? run.done[last] - run.best[last] : null;
  const deltaTag = delta == null ? "" : `<span class="${delta <= 0 ? "pos" : "neg"}">${clockDelta(delta)}</span>`;
  const head = `<div class="route-head">
      <span class="route-name">${esc(run.route.name)}</span>
      <span class="route-clock">${deltaTag}<b>${clock(elapsed)}</b></span>
    </div>`;
  if (run.finished != null) {
    const total = run.best?.[run.best.length - 1];
    const record = total != null && run.finished <= total;
    return `<div class="card route" data-key="route-done">${head}
      <div class="route-step"><div class="route-text">${record ? "Done: your best run." : "Done."} ${clock(run.finished)}</div></div>
      <div class="route-keys">Stop or start again on the Campaign page.</div>
    </div>`;
  }
  const step = steps[run.index];
  const next = steps[run.index + 1];
  // Asked for a minute and a half after the skip, then left to the
  // Campaign page.
  const [skipAt, skipSteps] = run.lastSkip ?? [0, []];
  const missed = elapsed - skipAt < 90 ? skipSteps.map((i) => steps[i]) : [];
  const zone = state.route.levels?.[step.section];
  return `<div class="card route" data-key="route">${head}
    <div class="route-where">${esc(step.section)}${zone ? ` · level ${zone}` : ""}<span>${run.index + 1} of ${steps.length}</span></div>
    <div class="route-step">
      <div class="route-text">${esc(step.text)}</div>
      ${step.reward ? `<div class="route-reward">${esc(step.reward)}</div>` : ""}
      <div class="route-ends">${step.until ? `Ends when you enter ${esc(step.until)}` : `<span class="key">${esc(keyLabel(state.route?.keys?.[0] ?? "NumpadAdd"))}</span> when done`}</div>
    </div>
    ${next ? `<div class="route-next"><span>Next</span>${esc(next.text)}</div>` : ""}
    ${missed.map((m) => `<div class="route-missed">Did you get ${esc(m.reward)} in ${esc(m.section)}? You moved on without ticking it.</div>`).join("")}
  </div>`;
}

const ROUTE_ONLY = document.documentElement.dataset.part === "route";

function render() {
  const next = document.createElement("template");
  // The run card has a window of its own, at the left of the screen.
  next.innerHTML = ROUTE_ONLY ? routeCard() : searchCard() + itemCard() + buildCard();
  morphChildren(document.getElementById("overlay"), next.content);
}

// ---------------------------------------------------------------- events

let hide = null;
let latestCopy = 0;
listen("overlay-item", (event) => {
  const it = event.payload;
  // A slower check of an earlier copy never replaces the latest one.
  if (it.copy < latestCopy) return;
  latestCopy = it.copy;
  if (it.status === "checking") state.itemSeq += 1;
  state.item = it;
  clearTimeout(hide);
  if (it.status !== "checking") {
    hide = setTimeout(() => { state.item = null; render(); }, ITEM_SECONDS * 1000);
  }
  const name = it.status === "done" ? it.check.item : it.name;
  const rarity = it.status === "done" ? it.check.rarity : it.rarity;
  loadIcon(artName(name, rarity));
  render();
});

listen("overlay-toggle", async () => {
  // The hotkey first dismisses an item verdict, then toggles the build card.
  if (state.item) {
    clearTimeout(hide);
    state.item = null;
    render();
    return;
  }
  state.showBuild = !state.showBuild;
  if (state.showBuild) state.build = await invoke("overlay_build").catch(() => null);
  render();
});

let searchHide = null;
listen("overlay-search", (event) => {
  state.search = event.payload;
  state.searchSeq += 1;
  clearTimeout(searchHide);
  searchHide = setTimeout(() => { state.search = null; render(); }, 6000);
  render();
});

listen("route", (event) => {
  state.route = event.payload;
  state.routeAt = Date.now();
  render();
});
invoke("route_view").then((view) => { state.route = view; state.routeAt = Date.now(); render(); }).catch(() => {});

// The route's clock ticks while a run is going.
setInterval(() => {
  const run = state.route?.run;
  if (run && run.finished == null) render();
}, 1000);

// The build card keeps up with the open build while it is shown.
setInterval(async () => {
  if (!state.showBuild) return;
  state.build = await invoke("overlay_build").catch(() => null);
  render();
}, 5000);

render();
