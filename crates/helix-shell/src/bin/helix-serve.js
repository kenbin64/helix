"use strict";
/* HELIX, the page.

   Navigation works like Explorer on purpose: a location, a history you can go
   back and forward through, and an Up button. What changes is what a location
   can be:

     home                   the libraries, and what to try
     search  { q }          everything matching words, with Related optional
     group   { lens }       one library: every image, every "landscape", a tag
     item    { cid }        inside one thing: its parts, one level down

   Up from an item goes to the group it belongs to. Up from a group goes home.
   That is the whole dimensional model, expressed in controls people already
   know: open to go in, Up to come out. */

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g,
  (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const state = {
  loc: { type: "home" },
  back: [],
  forward: [],
  items: [],           // what the view is currently showing
  selected: new Set(), // cids
  anchor: null,        // for shift-click ranges
  sort: { key: "name", dir: 1 },
  view: localStorage.getItem("helix.view") || "details",
  related: localStorage.getItem("helix.related") === "1",
  details: localStorage.getItem("helix.details") !== "0",
  libraries: [],
};

/* ---------------------------------------------------------------------------
   Talking to the server
   --------------------------------------------------------------------------- */

async function get(path, params = {}) {
  const url = path + "?" + new URLSearchParams(params);
  const r = await fetch(url, { headers: { "Accept": "application/json" }, priority: "high" });
  const data = await r.json().catch(() => ({ error: `HTTP ${r.status}` }));
  if (data.error) throw new Error(data.error);
  return data;
}

/* Anything that changes the disk, the vault, or launches a program goes as a
   POST carrying the session token. The server refuses it otherwise. */
async function act(path, params = {}) {
  const url = path + "?" + new URLSearchParams(params);
  const r = await fetch(url, { method: "POST", headers: { "X-Helix-Token": TOKEN }, priority: "high" });
  const data = await r.json().catch(() => ({ error: `HTTP ${r.status}` }));
  if (data.error) throw new Error(data.error);
  return data;
}

function toast(message) {
  document.querySelectorAll(".toast").forEach((t) => t.remove());
  const t = document.createElement("div");
  t.className = "toast";
  t.setAttribute("role", "status");
  t.textContent = message;
  document.body.appendChild(t);
  setTimeout(() => t.remove(), 2800);
}

/* ---------------------------------------------------------------------------
   Words and icons
   --------------------------------------------------------------------------- */

const GLYPH = {
  home: "\uE80F", image: "\uEB9F", pdf: "\uEA90", document: "\uE8A5",
  spreadsheet: "\uE80A", presentation: "\uE8A1", audio: "\uE8D6", video: "\uE714",
  archive: "\uF012", program: "\uECAA", binary: "\uE7C3", text: "\uE7C3",
  folder: "\uE8B7", tag: "\uE8EC", shape: "\uE9A9", taken: "\uE787",
  date: "\uE787", "camera-model": "\uE722", kind: "\uE8FD", search: "\uE721",
  related: "\uE71B", empty: "\uE7BA",
};

const KIND_LABEL = {
  image: "Pictures", pdf: "PDFs", document: "Documents", spreadsheet: "Spreadsheets",
  presentation: "Presentations", audio: "Music and audio", video: "Videos",
  archive: "Compressed", program: "Programs", binary: "Other",
};

const TYPE_LABEL = {
  image: "image", pdf: "PDF document", document: "document", spreadsheet: "spreadsheet",
  presentation: "presentation", audio: "audio", video: "video", archive: "archive",
  program: "program",
};

function kindOf(item) {
  return item.kind && item.kind !== "binary" ? item.kind : "text";
}

function typeName(item) {
  const ext = (item.ext || "").toUpperCase();
  // "PDF document", not "PDF PDF document".
  if (item.kind === "pdf") return "PDF document";
  const k = TYPE_LABEL[item.kind];
  if (k) return ext ? `${ext} ${k}` : k;
  return ext ? `${ext} file` : "File";
}

/* "landscape" under Shape reads fine; "C:/Users/kbingh/Desktop/resume" under
   Folders should read as "resume", with the full path kept for the tooltip. */
function groupName(kind, value) {
  if (kind === "kind") return KIND_LABEL[value] || value;
  if (kind === "dir") {
    // "." comes from indexing a relative path; name it rather than show a dot.
    if (value === "." || value === "") return "Top folder";
    const parts = value.split(/[\\/]/).filter((p) => p && p !== ".");
    return parts[parts.length - 1] || value;
  }
  if (kind === "shape") return value.charAt(0).toUpperCase() + value.slice(1);
  return value;
}

function lensName(lens) {
  const i = lens.indexOf(":");
  if (i < 0) return lens;
  return groupName(lens.slice(0, i), lens.slice(i + 1));
}

function sizeText(n) {
  if (!n) return "";
  const units = ["bytes", "KB", "MB", "GB"];
  let v = n, i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${n} bytes`;
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

/* Explorer's format: 5/21/2026 5:30 AM */
function dateText(secs) {
  if (!secs) return "";
  return new Date(secs * 1000).toLocaleString(undefined, {
    year: "numeric", month: "numeric", day: "numeric",
    hour: "numeric", minute: "2-digit",
  });
}

/* Small icons are type icons; only large icons and the preview show pictures.
   A browser allows six connections to one host, and filling the Details view
   with full-size images meant thirty-odd downloads (some over a megabyte) to
   draw twenty-pixel squares, while the details pane and the next search sat
   in the queue behind them. */
function iconHtml(item, big = false) {
  const k = kindOf(item);
  if (big && item.previewable) {
    const src = `/api/file?cid=${encodeURIComponent(item.cid)}`;
    return `<img src="${src}" loading="lazy" decoding="async" fetchpriority="low" alt="">`;
  }
  const glyph = GLYPH[k] || GLYPH.text;
  return big
    ? `<i class="ico k-${k}" style="font-size:44px;width:44px;height:44px">${glyph}</i>`
    : `<span class="fileicon"><i class="ico k-${k}">${glyph}</i></span>`;
}

/* ---------------------------------------------------------------------------
   Location and history
   --------------------------------------------------------------------------- */

function sameLoc(a, b) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function go(loc, { push = true } = {}) {
  if (push && !sameLoc(loc, state.loc)) {
    state.back.push(state.loc);
    state.forward = [];
  }
  state.loc = loc;
  state.selected.clear();
  state.anchor = null;
  if (loc.type !== "search") $("q").value = "";
  render();
}

function goBack() {
  if (!state.back.length) return;
  state.forward.push(state.loc);
  go(state.back.pop(), { push: false });
}

function goForward() {
  if (!state.forward.length) return;
  state.back.push(state.loc);
  go(state.forward.pop(), { push: false });
}

/* Up is the seed direction: from a thing to the group that gathers it. */
function goUp() {
  const loc = state.loc;
  if (loc.type === "item") {
    const lens = loc.from || (loc.folder ? `dir:${loc.folder}` : null);
    return lens ? go({ type: "group", lens }) : go({ type: "home" });
  }
  if (loc.type !== "home") go({ type: "home" });
}

function updateHistoryButtons() {
  $("back").disabled = !state.back.length;
  $("forward").disabled = !state.forward.length;
  $("up").disabled = state.loc.type === "home";
}

/* ---------------------------------------------------------------------------
   Address bar
   --------------------------------------------------------------------------- */

function renderAddress() {
  const loc = state.loc;
  const crumbs = [{ label: "Home", glyph: GLYPH.home, loc: { type: "home" } }];

  if (loc.type === "search") {
    crumbs.push({ label: `Search results for "${loc.q}"`, loc });
  } else if (loc.type === "group") {
    const kind = loc.lens.slice(0, loc.lens.indexOf(":"));
    const section = state.libraries.find((s) => s.kind === kind);
    crumbs.push({ label: section ? section.heading : kind, loc: { type: "home" } });
    crumbs.push({ label: lensName(loc.lens), loc });
  } else if (loc.type === "item") {
    if (loc.from) crumbs.push({ label: lensName(loc.from), loc: { type: "group", lens: loc.from } });
    crumbs.push({ label: loc.name || "Item", loc });
  }

  $("address").innerHTML = crumbs.map((c, i) => {
    const last = i === crumbs.length - 1;
    return (i ? `<i class="ico crumb-sep" aria-hidden="true">\uE76C</i>` : "")
      + `<button class="crumb${last ? " here" : ""}" data-i="${i}"
           ${last ? 'aria-current="location"' : ""}>`
      + (c.glyph ? `<i class="ico" style="margin-right:6px">${c.glyph}</i>` : "")
      + `${esc(c.label)}</button>`;
  }).join("");

  $("address").querySelectorAll(".crumb").forEach((b) => {
    b.onclick = () => go(crumbs[+b.dataset.i].loc);
  });
}

/* ---------------------------------------------------------------------------
   Navigation pane: the libraries the vault built for itself
   --------------------------------------------------------------------------- */

async function loadLibraries() {
  try {
    const d = await get("/api/groups", { per: 10 });
    state.libraries = d.sections || [];
  } catch (e) {
    state.libraries = [];
    toast(`Could not load libraries: ${e.message}`);
  }
  renderNav();
}

function renderNav() {
  const here = state.loc;
  const item = (glyph, label, count, loc, title = "") => {
    const active = sameLoc(here, loc) ? " here" : "";
    return `<button class="nav-item${active}" data-loc='${esc(JSON.stringify(loc))}'
              title="${esc(title || label)}">
              <i class="ico">${glyph}</i><span class="label">${esc(label)}</span>
              ${count ? `<span class="count">${count}</span>` : ""}</button>`;
  };

  let html = item(GLYPH.home, "Home", 0, { type: "home" });
  for (const section of state.libraries) {
    html += `<div class="nav-heading">${esc(section.heading)}</div>`;
    for (const g of section.groups) {
      const glyph = section.kind === "kind" ? (GLYPH[g.value] || GLYPH.text)
        : (GLYPH[section.kind] || GLYPH.folder);
      html += item(glyph, groupName(section.kind, g.value), g.count,
        { type: "group", lens: g.lens }, g.value);
    }
  }
  $("navpane").innerHTML = html;
  $("navpane").querySelectorAll(".nav-item").forEach((b) => {
    b.onclick = () => go(JSON.parse(b.dataset.loc));
  });
}

/* ---------------------------------------------------------------------------
   Home
   --------------------------------------------------------------------------- */

function renderHome() {
  state.items = [];
  $("banner").hidden = true;
  const sections = state.libraries;

  let html = `<div class="home">
    <h2>Find anything. Organised by what it is.</h2>
    <p class="lede">Every picture, document and file HELIX has indexed is grouped
      automatically by what it is, when it was made and what it mentions. Nothing
      was moved and no folders were created. Search finds files by their contents
      and by your notes; turn on <b>Related</b> to see what is connected to them.</p>`;

  if (!sections.length) {
    html += `<div class="empty"><i class="ico">${GLYPH.empty}</i>
      <div>Nothing indexed yet. Add a folder with <code>helix-shell ingest &lt;folder&gt;</code>.</div></div>`;
  }

  for (const section of sections) {
    html += `<h3>${esc(section.heading)}</h3><div class="cards">`;
    for (const g of section.groups.slice(0, 8)) {
      const glyph = section.kind === "kind" ? (GLYPH[g.value] || GLYPH.text)
        : (GLYPH[section.kind] || GLYPH.folder);
      const k = section.kind === "kind" ? `k-${g.value}` : "";
      html += `<button class="card" data-lens="${esc(g.lens)}" title="${esc(g.value)}">
          <i class="ico ${k}">${glyph}</i>
          <span style="min-width:0"><div class="t">${esc(groupName(section.kind, g.value))}</div>
          <div class="s">${g.count} item${g.count === 1 ? "" : "s"}</div></span></button>`;
    }
    html += `</div>`;
  }
  html += `</div>`;

  $("view").innerHTML = html;
  $("view").querySelectorAll(".card").forEach((c) => {
    c.onclick = () => go({ type: "group", lens: c.dataset.lens });
  });
  $("st-count").textContent = sections.length
    ? `${sections.reduce((a, s) => a + s.groups.length, 0)} libraries` : "";
  $("st-sel").textContent = "";
}
