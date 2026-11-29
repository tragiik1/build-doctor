import { esc } from "./format.js";

// A small Markdown subset (paragraphs, lists, tables, bold, italics, code)
// rendered from escaped text, so nothing in an answer can become markup.
// Numbers the check could not trace are marked; [n] links to source n.
export function markdown(text, unverified, sources) {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const out = [];
  let para = [];
  let list = null;
  let table = [];
  const flushPara = () => { if (para.length) out.push(`<p>${inline(para.join(" "), unverified, sources)}</p>`); para = []; };
  const flushList = () => { if (list) out.push(`<${list.tag}>${list.items.map((i) => `<li>${inline(i, unverified, sources)}</li>`).join("")}</${list.tag}>`); list = null; };
  const flushTable = () => {
    if (!table.length) return;
    const rows = table.filter((r) => !/^\|?[\s:|-]+\|?$/.test(r)).map((r) => r.replace(/^\||\|$/g, "").split("|").map((c) => c.trim()));
    const [header, ...body] = rows;
    out.push(`<table class="data md-table"><thead><tr>${header.map((c) => `<th>${inline(c, unverified, sources)}</th>`).join("")}</tr></thead><tbody>${body.map((r) => `<tr>${r.map((c) => `<td>${inline(c, unverified, sources)}</td>`).join("")}</tr>`).join("")}</tbody></table>`);
    table = [];
  };
  const flush = () => { flushPara(); flushList(); flushTable(); };
  for (const line of lines) {
    const bullet = line.match(/^\s*[-*•]\s+(.*)$/);
    const numbered = line.match(/^\s*\d+[.)]\s+(.*)$/);
    const heading = line.match(/^#{1,4}\s+(.*)$/);
    if (/^\s*\|.*\|\s*$/.test(line)) { flushPara(); flushList(); table.push(line.trim()); continue; }
    flushTable();
    if (!line.trim()) { flushPara(); flushList(); continue; }
    if (heading) { flush(); out.push(`<h4>${inline(heading[1], unverified, sources)}</h4>`); continue; }
    if (bullet || numbered) {
      flushPara();
      const tag = bullet ? "ul" : "ol";
      if (list && list.tag !== tag) flushList();
      if (!list) list = { tag, items: [] };
      list.items.push((bullet || numbered)[1]);
      continue;
    }
    if (list && /^\s{2,}\S/.test(line)) { list.items[list.items.length - 1] += " " + line.trim(); continue; }
    flushList();
    para.push(line.trim());
  }
  flush();
  return out.join("");
}

function inline(text, unverified, sources) {
  let html = esc(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*\w])\*([^*\s][^*]*?)\*(?!\w)/g, "$1<em>$2</em>");
  for (const n of unverified) {
    const pattern = new RegExp(`(^|[^\\w.,])(${esc(n).replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})(?![\\w]|[.,]\\d)`, "g");
    html = html.replace(pattern, `$1<mark class="unverified" title="Not found in Path of Building's results or a cited source">$2</mark>`);
  }
  return html.replace(/ ?\[(\d+)\]/g, (match, n) => {
    const src = sources[Number(n) - 1];
    return src ? `<sup class="cite">${src.url ? `<button class="link" data-open="${esc(src.url)}">${n}</button>` : n}</sup>` : match;
  });
}
