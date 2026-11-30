import test from "node:test";
import assert from "node:assert/strict";
import { compareWithGame, parseEntered } from "../lib/compare.js";

const overview = (extra = {}) => ({
  build: { treeOutdated: false },
  groups: [
    { title: "Defence", rows: [{ stat: "Life", value: 4512.4 }, { stat: "EnergyShield", value: 0 }] },
    { title: "Resistances", rows: [
      { stat: "FireResist", value: 75 }, { stat: "ColdResist", value: 60 },
      { stat: "LightningResist", value: 70 }, { stat: "ChaosResist", value: -10 },
    ] },
  ],
  assumptions: [],
  unsupported: [],
  ...extra,
});

test("typed numbers are read the way people write them", () => {
  assert.equal(parseEntered("4,512"), 4512);
  assert.equal(parseEntered(" 75% "), 75);
  assert.equal(parseEntered("-10"), -10);
  assert.equal(parseEntered(""), null);
  assert.equal(parseEntered("abc"), null);
});

test("whole numbers from the game match PoB's fractions", () => {
  const c = compareWithGame(overview(), { Life: "4512", FireResist: "75" });
  assert.equal(c.entered, 2);
  assert.equal(c.off, 0);
  assert.deepEqual(c.reasons, []);
  assert.equal(c.rows.find((r) => r.stat === "Mana"), undefined, "stats the build lacks are left out");
});

test("a shift in every elemental resistance points at the penalty", () => {
  const c = compareWithGame(
    overview({ assumptions: [{ var: "resistancePenalty", kind: "scenario", label: "Resistance penalty", value: "Act 2" }] }),
    { FireResist: "65", ColdResist: "50", LightningResist: "60" },
  );
  assert.equal(c.off, 3);
  assert.match(c.reasons[0], /10% lower in game/);
  assert.match(c.reasons[0], /“Act 2”/);
});

test("reasons come only from facts about the build", () => {
  const c = compareWithGame(
    overview({
      unsupported: [{ usable: false }, { usable: true }],
      assumptions: [{ var: "buffOnslaught", kind: "condition", label: "Do you have Onslaught?" }],
    }),
    { Life: "4800", FireResist: "75" },
  );
  assert.equal(c.off, 1);
  assert.equal(c.reasons.length, 3);
  assert.match(c.reasons[0], /cannot read 1 mod /);
  assert.match(c.reasons[1], /1 condition as always on/);
  assert.match(c.reasons[2], /older than your character/);
});
