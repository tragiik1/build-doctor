// Compare with the game: the numbers on the in-game character panel against
// Path of Building's, and what in the build explains a difference. Every
// reason given is a fact about the build (its settings, the mods PoB cannot
// read); nothing is guessed about the character.

/// What the character panel shows, by PoB stat.
export const GAME_STATS = [
  ["Life", "Life"],
  ["EnergyShield", "Energy shield"],
  ["Mana", "Mana"],
  ["Spirit", "Spirit"],
  ["FireResist", "Fire resistance"],
  ["ColdResist", "Cold resistance"],
  ["LightningResist", "Lightning resistance"],
  ["ChaosResist", "Chaos resistance"],
  ["Armour", "Armour"],
  ["Evasion", "Evasion"],
];

const ELEMENTS = ["FireResist", "ColdResist", "LightningResist"];

function pobValue(overview, stat) {
  for (const g of overview.groups) for (const r of g.rows) if (r.stat === stat) return r.value;
  return null;
}

/// A typed number: "4,512", " 75 ", "75%" → 4512, 75, 75; anything else null.
export function parseEntered(text) {
  const t = String(text ?? "").replace(/[,\s%]/g, "");
  if (!/^-?\d+(\.\d+)?$/.test(t)) return null;
  return Number(t);
}

/// The rows the build has, each with the player's number when typed, and
/// the reasons that fit the differences found.
export function compareWithGame(overview, entered) {
  const rows = GAME_STATS.map(([stat, label]) => {
    const pob = pobValue(overview, stat);
    const game = parseEntered(entered?.[stat]);
    // The game shows whole numbers; PoB keeps fractions.
    const diff = pob == null || game == null ? null : game - pob;
    return { stat, label, pob, game, diff, match: diff == null ? null : Math.abs(diff) < 1 };
  }).filter((r) => r.pob != null);

  const off = rows.filter((r) => r.match === false);
  const reasons = [];
  if (off.length) {
    const elemental = rows.filter((r) => ELEMENTS.includes(r.stat));
    const shift = elemental[0]?.diff;
    const penalty = overview.assumptions.find((a) => a.var === "resistancePenalty");
    if (elemental.length === 3 && elemental.every((r) => r.match === false && Math.abs(r.diff - shift) < 1)) {
      reasons.push(`All three elemental resistances are ${Math.abs(Math.round(shift))}% ${shift > 0 ? "higher" : "lower"} in game: what a different resistance penalty does. Path of Building's is ${penalty ? `set to “${penalty.value}”` : "its default, the endgame penalty"} (Configuration, Resistance penalty).`);
    }
    const unread = overview.unsupported.filter((m) => !m.usable).length;
    if (unread) {
      reasons.push(`Path of Building cannot read ${unread} ${unread === 1 ? "mod" : "mods"} on your gear, so its numbers leave ${unread === 1 ? "it" : "them"} out (listed under Not counted).`);
    }
    const conditions = overview.assumptions.filter((a) => a.kind === "condition");
    if (conditions.length) {
      const named = conditions.slice(0, 3).map((a) => `“${a.label}”`).join(", ");
      reasons.push(`Path of Building counts ${conditions.length} ${conditions.length === 1 ? "condition" : "conditions"} as always on (${named}${conditions.length > 3 ? ", …" : ""}). The game shows only what is active at that moment, so compare in town with nothing active, or untick them in Path of Building.`);
    }
    if (overview.build.treeOutdated) {
      reasons.push(`The build uses passive tree ${overview.build.treeVersion}; Path of Building's latest is ${overview.build.latestTreeVersion}. Converting it in Path of Building may change its numbers.`);
    }
    reasons.push("The build may be older than your character. Import the character again in Path of Building (or copy a new code from poe.ninja) and open it here again.");
  }
  return { rows, entered: rows.filter((r) => r.game != null).length, off: off.length, reasons };
}
