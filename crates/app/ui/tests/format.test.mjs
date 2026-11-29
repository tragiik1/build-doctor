// node --test crates/app/ui/tests
import test from "node:test";
import assert from "node:assert/strict";
import { esc, fmt, pct, signed, pointChange, tone, sameSet, oneLine } from "../lib/format.js";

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
