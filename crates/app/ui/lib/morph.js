// A redraw changes the page in place rather than replacing it: elements that
// stay keep their scroll, focus, open sections and running transitions, and
// only new elements play their entrance. Elements with a data-key are
// matched by key (a different key means a new element); the rest by position
// and tag.

const keyOf = (n) => (n.nodeType === 1 ? n.getAttribute("data-key") : null);

export function morphChildren(from, to) {
  const incoming = [...to.childNodes];
  const keys = new Set(incoming.map(keyOf).filter((k) => k != null));
  let cur = from.firstChild;
  const dropStale = () => {
    while (cur && keyOf(cur) != null && !keys.has(keyOf(cur))) {
      const gone = cur;
      cur = cur.nextSibling;
      gone.remove();
    }
  };
  for (const t of incoming) {
    dropStale();
    const key = keyOf(t);
    let match = null;
    if (key != null) {
      for (let n = cur; n; n = n.nextSibling) if (keyOf(n) === key) { match = n; break; }
    } else if (cur && keyOf(cur) == null && cur.nodeType === t.nodeType && cur.nodeName === t.nodeName) {
      match = cur;
    }
    if (!match) {
      from.insertBefore(t, cur);
      continue;
    }
    if (match === cur) cur = cur.nextSibling;
    else from.insertBefore(match, cur);
    morphNode(match, t);
  }
  while (cur) {
    const gone = cur;
    cur = cur.nextSibling;
    gone.remove();
  }
}

function morphNode(f, t) {
  if (f.nodeType !== 1) {
    if (f.nodeValue !== t.nodeValue) f.nodeValue = t.nodeValue;
    return;
  }
  // Placed by script after each redraw (the nav indicator).
  if (f.hasAttribute("data-measured")) return;
  const focused = f === document.activeElement;
  for (const { name } of [...f.attributes]) {
    if (t.hasAttribute(name)) continue;
    // A section the player opened stays open.
    if (name === "open" && f.tagName === "DETAILS") continue;
    f.removeAttribute(name);
  }
  for (const { name, value } of [...t.attributes]) {
    if (f.getAttribute(name) !== value) f.setAttribute(name, value);
  }
  if (f.tagName === "TEXTAREA") {
    if (!focused && f.value !== t.textContent) f.value = t.textContent;
    return;
  }
  morphChildren(f, t);
  if (f.tagName === "INPUT") {
    if (f.type === "checkbox") f.checked = t.hasAttribute("checked");
    else if (!focused && f.value !== (t.getAttribute("value") ?? "")) f.value = t.getAttribute("value") ?? "";
  } else if (f.tagName === "SELECT") {
    const chosen = [...t.options].find((o) => o.hasAttribute("selected")) ?? t.options[0];
    if (chosen && f.value !== chosen.value) f.value = chosen.value;
  }
}
