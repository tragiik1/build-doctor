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
