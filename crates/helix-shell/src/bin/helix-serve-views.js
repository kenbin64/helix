"use strict";
/* HELIX: loading, the Details and Tiles views, sorting and selection. */

/* ---------------------------------------------------------------------------
   Loading what a location shows
   --------------------------------------------------------------------------- */

let loadSeq = 0;   // a slow response must not overwrite a newer location

async function loadItems() {
  const loc = state.loc;
  const seq = ++loadSeq;
  $("view").innerHTML = `<div class="empty">Loading…</div>`;
  $("st-count").textContent = "";
  $("st-sel").textContent = "";
  let items = [];
  let banner = "";
  try {
    if (loc.type === "search") {
      if (state.related) {
        const d = await get("/api/traverse", { q: loc.q, limit: 80 });
        items = d.nodes || [];
        const found = items.filter((n) => n.hop === 0).length;
        const reached = items.length - found;
        banner = `${found} match "${loc.q}" directly. ${reached} more are related to them by a shared property.`;
      } else {
        const d = await get("/api/search", { q: loc.q, limit: 80 });
        items = d.hits || [];
      }
    } else if (loc.type === "group") {
      const d = await get("/api/group", { lens: loc.lens, limit: 500 });
      items = d.items || [];
    }
  } catch (e) {
    if (seq !== loadSeq) return;
    $("view").innerHTML = `<div class="empty"><i class="ico">${GLYPH.empty}</i><div>${esc(e.message)}</div></div>`;
    return;
  }
  if (seq !== loadSeq) return;

  // Search can return one file twice: a match in its text and one in a note.
  const seen = new Set();
  state.items = items.filter((it) => !seen.has(it.cid) && seen.add(it.cid));
  $("banner").hidden = !banner;
  $("banner").innerHTML = banner ? `<i class="ico">${GLYPH.related}</i>${esc(banner)}` : "";
  renderItems();
}

/* Down one level: what a single thing is made of. */
async function loadInside(loc) {
  const seq = ++loadSeq;
  $("banner").hidden = true;
  $("view").innerHTML = `<div class="empty">Loading…</div>`;
  try {
    const d = await get("/api/down", { cid: loc.cid });
    if (seq !== loadSeq) return;
    state.items = [];
    const parts = d.parts || [];
    const heading = d.kind === "facts" ? "What this file contains" : `${parts.length} ${d.kind}`;
    $("view").innerHTML = parts.length
      ? `<div class="home"><h2>${esc(loc.name)}</h2>
          <p class="lede">${esc(heading)}. Press Up to return to where this came from.</p>
          ${parts.map((p) => `<div class="part"><b>${esc(p.label)}</b><span>${esc(p.text)}</span></div>`).join("")}
         </div>`
      : `<div class="empty"><i class="ico">${GLYPH.empty}</i>
          <div>${esc(loc.name)} has no separable parts.</div></div>`;
    $("st-count").textContent = parts.length ? `${parts.length} parts` : "";
    $("st-sel").textContent = "";
  } catch (e) {
    if (seq === loadSeq) $("view").innerHTML = `<div class="empty">${esc(e.message)}</div>`;
  }
}

/* ---------------------------------------------------------------------------
   Sorting
   --------------------------------------------------------------------------- */

const COLUMNS = [
  { key: "name", label: "Name", width: "" },
  { key: "modified", label: "Date modified", width: "170px" },
  { key: "type", label: "Type", width: "150px" },
  { key: "size", label: "Size", width: "96px", num: true },
];

function sortValue(item, key) {
  switch (key) {
    case "modified": return item.modified || 0;
    case "size": return item.size || 0;
    case "type": return typeName(item).toLowerCase();
    case "via": return (item.via || "").toLowerCase();
    default: return (item.name || "").toLowerCase();
  }
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

function sorted() {
  const { key, dir } = state.sort;
  return [...state.items].sort((a, b) => {
    const x = sortValue(a, key), y = sortValue(b, key);
    const c = typeof x === "number" ? x - y : collator.compare(x, y);
    return c * dir || collator.compare(a.name || "", b.name || "");
  });
}

/* Newest and largest first when a date or size column is first clicked,
   because that is almost always what someone clicking it wants. */
function setSort(key) {
  state.sort = state.sort.key === key
    ? { key, dir: -state.sort.dir }
    : { key, dir: key === "modified" || key === "size" ? -1 : 1 };
  renderItems();
}

/* ---------------------------------------------------------------------------
   Details and Tiles views
   --------------------------------------------------------------------------- */

function renderItems() {
  const items = sorted();
  const showVia = items.some((it) => it.via || it.viaNote);
  const cols = showVia ? [...COLUMNS, { key: "via", label: "Found via", width: "150px" }] : COLUMNS;

  if (!items.length) {
    const words = state.loc.type === "search"
      ? `No items match "${esc(state.loc.q)}".${state.related ? "" : " Try turning on Related."}`
      : "This library is empty.";
    $("view").innerHTML = `<div class="empty"><i class="ico">${GLYPH.search}</i><div>${words}</div></div>`;
    updateStatus();
    return;
  }

  if (state.view === "tiles") {
    $("view").innerHTML = `<div class="tiles" role="listbox" aria-multiselectable="true">${
      items.map((it) => `
        <div class="tile${state.selected.has(it.cid) ? " sel" : ""}" data-cid="${esc(it.cid)}"
             role="option" aria-selected="${state.selected.has(it.cid)}" title="${esc(it.source)}">
          <div class="pic">${iconHtml(it, true)}</div>
          <div class="cap">${esc(it.name)}</div>
        </div>`).join("")}</div>`;
  } else {
    const arrow = (k) => state.sort.key !== k ? ""
      : `<i class="ico sort">${state.sort.dir > 0 ? "" : ""}</i>`;
    $("view").innerHTML = `<table class="grid" role="grid" aria-multiselectable="true">
      <colgroup>${cols.map((c) => `<col${c.width ? ` style="width:${c.width}"` : ""}>`).join("")}</colgroup>
      <thead><tr>${cols.map((c) => `<th class="${c.num ? "num" : ""}" data-sort="${c.key}"
          aria-sort="${state.sort.key === c.key ? (state.sort.dir > 0 ? "ascending" : "descending") : "none"}">
          ${esc(c.label)}${arrow(c.key)}</th>`).join("")}</tr></thead>
      <tbody>${items.map((it) => `
        <tr class="${state.selected.has(it.cid) ? "sel" : ""}" data-cid="${esc(it.cid)}"
            aria-selected="${state.selected.has(it.cid)}" title="${esc(it.source)}">
          <td><div class="namecell">${iconHtml(it)}<span class="txt">${esc(it.name)}</span></div></td>
          <td>${esc(dateText(it.modified))}</td>
          <td>${esc(typeName(it))}</td>
          <td class="num">${esc(sizeText(it.size))}</td>
          ${showVia ? `<td>${it.viaNote ? `<span class="via">your note</span>`
            : it.hop === 0 ? `<span class="via">search match</span>`
            : it.via ? `<span class="via" title="${esc(it.via)}">${esc(lensName(it.via))}</span>`
            : ""}</td>` : ""}
        </tr>`).join("")}</tbody></table>`;
    $("view").querySelectorAll("th[data-sort]").forEach((th) => {
      th.onclick = () => setSort(th.dataset.sort);
    });
  }
  wireItems();
  updateStatus();
  updateCommands();
}

function wireItems() {
  $("view").querySelectorAll("[data-cid]").forEach((el) => {
    el.onclick = (e) => select(el.dataset.cid, e);
    el.ondblclick = () => openItem(itemById(el.dataset.cid));
    el.oncontextmenu = (e) => {
      e.preventDefault();
      if (!state.selected.has(el.dataset.cid)) select(el.dataset.cid, {});
      showMenu(e.clientX, e.clientY);
    };
  });
}

const itemById = (cid) => state.items.find((it) => it.cid === cid);
const selectedItems = () => sorted().filter((it) => state.selected.has(it.cid));

/* ---------------------------------------------------------------------------
   Selection: click, Ctrl+click and Shift+click, as Explorer does
   --------------------------------------------------------------------------- */

function select(cid, e) {
  const order = sorted().map((it) => it.cid);
  if (e.shiftKey && state.anchor && order.includes(state.anchor)) {
    const a = order.indexOf(state.anchor), b = order.indexOf(cid);
    if (!e.ctrlKey) state.selected.clear();
    for (let i = Math.min(a, b); i <= Math.max(a, b); i++) state.selected.add(order[i]);
  } else if (e.ctrlKey || e.metaKey) {
    state.selected.has(cid) ? state.selected.delete(cid) : state.selected.add(cid);
    state.anchor = cid;
  } else {
    state.selected.clear();
    state.selected.add(cid);
    state.anchor = cid;
  }
  refreshSelection();
}

function selectAll() {
  state.items.forEach((it) => state.selected.add(it.cid));
  refreshSelection();
}

function clearSelection() {
  state.selected.clear();
  refreshSelection();
}

function refreshSelection() {
  $("view").querySelectorAll("[data-cid]").forEach((el) => {
    const on = state.selected.has(el.dataset.cid);
    el.classList.toggle("sel", on);
    el.setAttribute("aria-selected", on);
  });
  updateStatus();
  updateCommands();
  renderDetails();
}

function moveSelection(step) {
  const order = sorted().map((it) => it.cid);
  if (!order.length) return;
  const current = state.anchor ? order.indexOf(state.anchor) : -1;
  const next = Math.max(0, Math.min(order.length - 1, current + step));
  select(order[next], {});
  const el = $("view").querySelector(`[data-cid="${CSS.escape(order[next])}"]`);
  if (el) el.scrollIntoView({ block: "nearest" });
}

function updateStatus() {
  const n = state.items.length;
  $("st-count").textContent = n ? `${n} item${n === 1 ? "" : "s"}` : "";
  const sel = selectedItems();
  const bytes = sel.reduce((a, it) => a + (it.size || 0), 0);
  $("st-sel").textContent = sel.length
    ? `${sel.length} item${sel.length === 1 ? "" : "s"} selected${bytes ? `   ${sizeText(bytes)}` : ""}`
    : "";
}

function updateCommands() {
  const n = state.selected.size;
  $("c-open").disabled = n !== 1;
  $("c-rename").disabled = n !== 1;
  $("c-copy").disabled = n === 0;
  $("c-location").disabled = n !== 1;
  $("c-tag").disabled = n === 0;
}
