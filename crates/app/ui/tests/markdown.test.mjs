// node --test crates/app/ui/tests
import test from "node:test";
import assert from "node:assert/strict";
import { markdown } from "../lib/markdown.js";

test("nothing in an answer becomes markup", () => {
  const html = markdown(`<img src=x onerror="alert(1)"> and <script>x</script>`, [], []);
  assert.ok(!html.includes("<img"), html);
  assert.ok(!html.includes("<script"), html);
  assert.ok(html.includes("&lt;img"), html);
});

test("paragraphs, emphasis, lists and tables", () => {
  const html = markdown("**Bold** and *italic* and `code`\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |", [], []);
  assert.ok(html.includes("<strong>Bold</strong>"));
  assert.ok(html.includes("<em>italic</em>"));
  assert.ok(html.includes("<code>code</code>"));
  assert.ok(html.includes("<ul><li>one</li><li>two</li></ul>"));
  assert.ok(html.includes("<th>a</th>") && html.includes("<td>2</td>"));
});

test("unverified numbers are marked, and only whole numbers", () => {
  const html = markdown("Fire res 75% and 1,234 DPS, not 11,234.", ["1,234"], []);
  assert.equal(html.match(/<mark/g)?.length, 1, html);
  assert.ok(html.includes(">1,234</mark>"), html);
});

test("citations link to their source; unknown ones stay text", () => {
  const sources = [{ title: "Wiki", url: `https://www.poe2wiki.net/a"b` }];
  const html = markdown("Resistance caps at 75% [1], see [9].", [], sources);
  assert.ok(html.includes('data-open="https://www.poe2wiki.net/a&quot;b"'), html);
  assert.ok(html.includes("[9]"), html);
});
