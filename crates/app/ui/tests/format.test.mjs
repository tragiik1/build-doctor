// node --test crates/app/ui/tests
import test from "node:test";
import assert from "node:assert/strict";
import { esc, fmt, pct, signed, pointChange, tone, sameSet, oneLine, keyLabel, keyFromEvent, mouseKeyFromEvent } from "../lib/format.js";

test("esc escapes everything that could become markup", () => {
  assert.equal(esc(`<a href="x" onclick='y'>&</a>`), "&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;&amp;&lt;/a&gt;");
  assert.equal(esc(null), "");
  assert.equal(esc(42), "42");
});

test("fmt rounds by size and marks missing numbers", () => {
  assert.equal(fmt(11908790.84), "11,908,791");
  assert.equal(fmt(123.456), "123.5");
  assert.equal(fmt(45.125), "45.13");
  assert.equal(fmt(null), "–");
  assert.equal(fmt(NaN), "–");
});

test("changes read as signed percentages and points", () => {
  assert.equal(pct(100, 125), 25);
  assert.equal(pct(0, 5), 0);
  assert.equal(signed(4.04), "+4.0%");
  assert.equal(signed(-0.9), "−0.9%");
  assert.equal(signed(0.01), "0%");
  assert.equal(pointChange(-5), "−5 pts");
  assert.equal(tone(3), "pos");
  assert.equal(tone(-3), "neg");
  assert.equal(tone(0.01), "faint");
});

test("sets and lines", () => {
  assert.ok(sameSet(new Set(["a", "b"]), new Set(["b", "a"])));
  assert.ok(!sameSet(new Set(["a"]), new Set(["a", "b"])));
  assert.equal(oneLine("a\n b\t\tc"), "a; b; c");
});

import { duration, divines } from "../lib/format.js";

test("time played reads like a clock a person would say", () => {
  assert.equal(duration(0), "0 min");
  assert.equal(duration(45 * 60), "45 min");
  assert.equal(duration(65 * 60), "1 h 05 min");
  assert.equal(duration(120 * 60), "2 h");
  assert.equal(duration(12.4 * 3600), "12 h");
});

test("divines show gains and losses", () => {
  assert.equal(divines(12.54, true), "+12.5 div");
  assert.equal(divines(-3, true), "−3 div");
  assert.equal(divines(0.01, true), "0 div");
  assert.equal(divines(6524), "6,524 div");
  assert.equal(divines(-2), "−2 div");
  assert.equal(divines(null), "–");
});

import { parseAmount } from "../lib/format.js";

test("typed amounts read the way people write them", () => {
  assert.equal(parseAmount("4,512"), 4512);
  assert.equal(parseAmount("1,234,567"), 1234567);
  assert.equal(parseAmount("4 512"), 4512);
  assert.equal(parseAmount("1,5"), 1.5, "a decimal comma");
  assert.equal(parseAmount("12,75"), 12.75);
  assert.equal(parseAmount("1.5"), 1.5);
  assert.equal(parseAmount("1.234,5"), 1234.5);
  assert.equal(parseAmount("1,234.5"), 1234.5);
  assert.equal(parseAmount("1.234.567"), 1234567);
  assert.equal(parseAmount(" 75% "), 75);
  assert.equal(parseAmount("-10"), -10);
  assert.equal(parseAmount("0"), 0);
  for (const bad of ["", " ", "abc", "1,2,3", "1..5", "5 div", null, undefined]) assert.equal(parseAmount(bad), null, String(bad));
});

import { clock, clockDelta } from "../lib/format.js";

test("run times read like a split timer", () => {
  assert.equal(clock(0), "0:00");
  assert.equal(clock(247), "4:07");
  assert.equal(clock(1721), "28:41");
  assert.equal(clock(3725), "1:02:05");
  assert.equal(clockDelta(-31), "−0:31");
  assert.equal(clockDelta(64), "+1:04");
  assert.equal(clockDelta(0), "+0:00");
});

test("hotkeys read as the player sees them", () => {
  assert.equal(keyLabel("NumpadAdd"), "Num +");
  assert.equal(keyLabel("NumpadSubtract"), "Num −");
  assert.equal(keyLabel("Alt+KeyN"), "Alt N");
  assert.equal(keyLabel("Control+Shift+Digit5"), "Ctrl Shift 5");
  assert.equal(keyLabel("F9"), "F9");
  assert.equal(keyLabel("Numpad7"), "Num 7");
  assert.equal(keyFromEvent({ key: "+", code: "NumpadAdd" }), "NumpadAdd");
  assert.equal(keyFromEvent({ key: "n", code: "KeyN", altKey: true }), "Alt+KeyN");
  assert.equal(keyFromEvent({ key: "Shift", code: "ShiftLeft", shiftKey: true }), null);
  assert.equal(keyLabel("Mouse4"), "Mouse 4");
  assert.equal(keyLabel("Mouse5"), "Mouse 5");
  assert.equal(mouseKeyFromEvent({ button: 3 }), "Mouse4");
  assert.equal(mouseKeyFromEvent({ button: 4 }), "Mouse5");
  assert.equal(mouseKeyFromEvent({ button: 0 }), null);
  assert.equal(mouseKeyFromEvent({ button: 2 }), null);
});
