// Formatting shared by every page: escaping and numbers as shown.

export const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

export function fmt(v) {
  if (v == null || Number.isNaN(v)) return "–";
  const abs = Math.abs(v);
  const digits = abs >= 1000 ? 0 : abs >= 100 ? 1 : 2;
  return v.toLocaleString("en-US", { maximumFractionDigits: digits });
}

export function pct(before, after) {
  return before === 0 ? 0 : ((after - before) / before) * 100;
}

export function signed(change) {
  if (Math.abs(change) < 0.05) return "0%";
  return (change > 0 ? "+" : "−") + Math.abs(change).toFixed(1) + "%";
}

// A change in percentage points ("+3 pts"), for values that are percentages.
export function pointChange(points) {
  if (Math.abs(points) < 0.05) return "0";
  return `${points > 0 ? "+" : "−"}${fmt(Math.abs(points))} pts`;
}

export function tone(change) {
  return Math.abs(change) < 0.05 ? "faint" : change > 0 ? "pos" : "neg";
}

export function sameSet(a, b) {
  return a && b && a.size === b.size && [...a].every((x) => b.has(x));
}

export function oneLine(v) {
  return String(v).split(/[\n\t]+/).map((s) => s.trim()).filter(Boolean).join("; ");
}

/// Time played: "45 min", "1 h 05 min", "12 h".
export function duration(seconds) {
  const m = Math.max(0, Math.round((seconds ?? 0) / 60));
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  const rest = m % 60;
  return h >= 10 || !rest ? `${h} h` : `${h} h ${String(rest).padStart(2, "0")} min`;
}

/// Divines, signed for a gain or loss: "+12.5 div", "−3 div", "0 div".
export function divines(v, withSign = false) {
  if (v == null || !Number.isFinite(v)) return "–";
  const a = Math.abs(v);
  const n = a >= 100 ? Math.round(a).toLocaleString("en-US") : String(Math.round(a * 10) / 10);
  const sign = !withSign || n === "0" ? (v < 0 && n !== "0" ? "−" : "") : v > 0 ? "+" : "−";
  return `${sign}${n} div`;
}

/// A number as a person types it, or null: "4,512" and "4 512" are
/// thousands, "1,5" and "1.5" are decimals, "1.234,5" and "1,234.5" both
/// read the last mark as the decimal point. A trailing % is allowed.
export function parseAmount(text) {
  let t = String(text ?? "").replace(/[\s  ]/g, "").replace(/%$/, "");
  if (!t) return null;
  const comma = t.lastIndexOf(",");
  const dot = t.lastIndexOf(".");
  if (comma >= 0 && dot >= 0) {
    // Both marks: the last one is the decimal point.
    t = comma > dot ? t.replace(/\./g, "").replace(",", ".") : t.replace(/,/g, "");
  } else if (comma >= 0) {
    t = /^-?\d{1,3}(,\d{3})+$/.test(t) ? t.replace(/,/g, "") : t.replace(",", ".");
  } else if (/^-?\d{1,3}(\.\d{3}){2,}$/.test(t)) {
    t = t.replace(/\./g, "");
  }
  return /^-?\d+(\.\d+)?$/.test(t) ? Number(t) : null;
}

/// A run's time: "4:07", "28:41", "1:02:05".
export function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds ?? 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/// Ahead of (−) or behind (+) a best time: "−0:31", "+1:04".
export function clockDelta(seconds) {
  return `${seconds < 0 ? "−" : "+"}${clock(Math.abs(seconds))}`;
}

const KEY_NAMES = {
  CommandOrControl: "Ctrl", Control: "Ctrl", Ctrl: "Ctrl", Alt: "Alt", Shift: "Shift", Super: "Win",
  NumpadAdd: "Num +", NumpadSubtract: "Num −", NumpadMultiply: "Num *", NumpadDivide: "Num /",
  NumpadDecimal: "Num .", NumpadEnter: "Num Enter", NumpadEqual: "Num =",
  PageUp: "Page Up", PageDown: "Page Down", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→",
  Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\",
  Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Insert: "Insert", Delete: "Delete",
  Home: "Home", End: "End", Mouse4: "Mouse 4", Mouse5: "Mouse 5",
};

/// A hotkey as the player reads it: "Alt+KeyN" → "Alt N", "NumpadAdd" → "Num +".
export function keyLabel(accel) {
  if (!accel) return "";
  return accel.split("+").map((part) => KEY_NAMES[part]
    ?? part.replace(/^Key([A-Z])$/, "$1").replace(/^Digit(\d)$/, "$1").replace(/^Numpad(\d)$/, "Num $1")).join(" ");
}

/// The hotkey a key press makes, in the hotkey plugin's spelling, or null
/// while only modifiers are down.
export function keyFromEvent(event) {
  if (["Control", "Alt", "Shift", "Meta", "OS"].includes(event.key)) return null;
  if (!event.code) return null;
  const mods = [event.ctrlKey && "Control", event.altKey && "Alt", event.shiftKey && "Shift"].filter(Boolean);
  return [...mods, event.code].join("+");
}

/// A mouse side button in the stored spelling (back is Mouse4, forward
/// Mouse5), or null for any other button.
export function mouseKeyFromEvent(event) {
  return { 3: "Mouse4", 4: "Mouse5" }[event.button] ?? null;
}
