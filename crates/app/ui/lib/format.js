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
