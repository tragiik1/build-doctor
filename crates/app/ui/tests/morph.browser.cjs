// The page morph in a real browser (Playwright's Chromium):
//   node crates/app/ui/tests/morph.browser.cjs
// Not in CI, which has no browser for it.
const { chromium } = require('playwright');
const fs = require('fs');
(async () => {
  const src = fs.readFileSync(require('path').join(__dirname, '../lib/morph.js'), 'utf8').replace(/^export /gm, '');
  const browser = await chromium.launch();
  const page = await browser.newPage();
  await page.setContent('<div id="root"></div>');
  await page.addScriptTag({ content: src + '\nwindow.morph = (html) => { const t = document.createElement("template"); t.innerHTML = html; morphChildren(document.getElementById("root"), t.content); };' });
  const r = await page.evaluate(() => {
    const out = {};
    const root = document.getElementById('root');
    morph('<input id="a" value=""><details id="d"><summary>x</summary>y</details><div data-key="p1"><span>one</span></div><select id="s"><option value="1">1</option><option value="2" selected>2</option></select>');
    const input = document.getElementById('a'); input.focus(); input.value = 'typed'; input.setSelectionRange(2, 2);
    document.getElementById('d').open = true;
    const p1 = root.querySelector('[data-key="p1"]');
    morph('<input id="a" value=""><details id="d"><summary>x</summary>y</details><div data-key="p1"><span>two</span></div><select id="s"><option value="1" selected>1</option><option value="2">2</option></select>');
    out.sameInput = document.getElementById('a') === input;
    out.focusKept = document.activeElement === input;
    out.valueKept = input.value === 'typed';
    out.caretKept = input.selectionStart === 2;
    out.detailsOpen = document.getElementById('d').open;
    out.sameKeyedReused = root.querySelector('[data-key="p1"]') === p1;
    out.textUpdated = p1.textContent === 'two';
    out.selectFollows = document.getElementById('s').value === '1';
    morph('<input id="a" value=""><details id="d"><summary>x</summary>y</details><div data-key="p2"><span>three</span></div>');
    out.newKeyNewElement = root.querySelector('[data-key="p2"]') !== p1 && !root.querySelector('[data-key="p1"]');
    out.removed = !document.getElementById('s');
    input.blur();
    morph('<input id="a" value="from state">');
    out.unfocusedFollowsMarkup = document.getElementById('a').value === 'from state';
    out.extrasRemoved = root.children.length === 1;
    return out;
  });
  console.log(r);
  console.log(Object.values(r).every(Boolean) ? 'ALL PASS' : 'FAILURES');
  await browser.close();
})();
