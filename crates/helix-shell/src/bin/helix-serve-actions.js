"use strict";
/* HELIX: the details pane, commands, menus, dialogs, keyboard, and start-up. */

/* ---------------------------------------------------------------------------
   Details pane: the thing itself, then what it is part of, then its notes
   --------------------------------------------------------------------------- */

let detailsSeq = 0;

async function renderDetails() {
  const pane = $("details");
  if (!state.details) return;
  const sel = selectedItems();
  const seq = ++detailsSeq;

  if (sel.length === 0) {
    pane.innerHTML = `<div class="none"><i class="ico" style="font-size:40px;width:40px;height:40px">\uE946</i>
      <p>Select an item to see its details.</p></div>`;
    return;
  }
  if (sel.length > 1) {
    const bytes = sel.reduce((a, it) => a + (it.size || 0), 0);
    pane.innerHTML = `<div class="d-name">${sel.length} items selected</div>
      <div class="d-sub">${sizeText(bytes) || ""}</div>
      <div class="d-actions">
        <button class="btn" data-do="tag"><i class="ico">\uE8EC</i>Add a tag</button>
        <button class="btn" data-do="copy"><i class="ico">\uE8C8</i>Copy paths</button>
      </div>
      <p class="hint">Tagging several items groups them under that tag in the
        navigation pane. Nothing on disk moves.</p>`;
    wireDetailButtons(pane);
    return;
  }

  const it = sel[0];
  const src = `/api/file?cid=${encodeURIComponent(it.cid)}`;
  const k = kindOf(it);
  let preview;
  if (!it.exists) preview = `<i class="ico">\uE783</i>`;
  else if (it.kind === "image" && it.previewable) preview = `<img src="${src}" decoding="async" alt="">`;
  else if (it.kind === "pdf") preview = `<embed src="${src}" type="application/pdf">`;
  else if (it.kind === "audio") preview = `<audio controls src="${src}"></audio>`;
  else if (it.kind === "video") preview = `<video controls src="${src}"></video>`;
  else preview = `<i class="ico k-${k}">${GLYPH[k] || GLYPH.text}</i>`;

  pane.innerHTML = `
    <div class="d-preview">${preview}</div>
    <div class="d-name" title="Rename (F2)">${esc(it.name)}</div>
    <div class="d-sub">${esc(typeName(it))}${it.exists ? "" : " · no longer on disk"}</div>
    <div class="d-actions">
      <button class="btn accent" data-do="open"><i class="ico">\uE8E5</i>Open</button>
      <button class="btn" data-do="openwith" title="Choose which app opens it">Open with…</button>
      <button class="btn" data-do="rename" title="Rename (F2)"><i class="ico">\uE8AC</i></button>
      <button class="btn" data-do="inside" title="Show what this file contains"><i class="ico">\uE8B5</i></button>
    </div>

    <div class="section-h">Properties</div>
    <dl class="props" id="d-props">
      <dt>Size</dt><dd>${esc(sizeText(it.size) || "unknown")}</dd>
      <dt>Modified</dt><dd>${esc(dateText(it.modified) || "unknown")}</dd>
      <dt>Location</dt><dd><a class="link" data-do="location" title="Show in folder">${esc(it.folder || "")}</a></dd>
    </dl>

    <div class="section-h">Part of</div>
    <div class="chips" id="d-groups"><span class="hint">Loading…</span></div>

    <div class="section-h">Your notes</div>
    <p class="hint">Kept by HELIX and searchable. The file itself is never changed.</p>
    <div id="d-notes"></div>`;
  wireDetailButtons(pane);

  // Facts read from inside the file join the property list.
  get("/api/down", { cid: it.cid }).then((d) => {
    if (seq !== detailsSeq || d.kind !== "facts") return;
    $("d-props").insertAdjacentHTML("beforeend",
      (d.parts || []).map((p) => `<dt>${esc(p.label.charAt(0).toUpperCase() + p.label.slice(1))}</dt>
        <dd>${esc(p.text)}</dd>`).join(""));
  }).catch(() => {});

  // The groups this thing belongs to. Each one is a place you can go.
  get("/api/up", { cid: it.cid }).then((d) => {
    if (seq !== detailsSeq) return;
    const useful = (d.lenses || []).filter((l) => l.shared > 1 &&
      LIBRARY_PREFIXES.some((p) => l.lens.startsWith(p)));
    $("d-groups").innerHTML = useful.length
      ? useful.slice(0, 14).map((l) => `
          <button class="chip" data-lens="${esc(l.lens)}" title="${esc(l.lens)}">
            <span>${esc(lensName(l.lens))}</span><span class="n">${l.shared}</span></button>`).join("")
      : `<span class="hint">Not grouped with anything yet.</span>`;
    $("d-groups").querySelectorAll(".chip").forEach((c) => {
      c.onclick = () => go({ type: "group", lens: c.dataset.lens });
    });
  }).catch(() => { if (seq === detailsSeq) $("d-groups").innerHTML = ""; });

  renderNotes(it, seq);
}

const LIBRARY_PREFIXES = ["kind:", "tag:", "shape:", "taken:", "camera-model:", "date:", "dir:"];

async function renderNotes(it, seq) {
  try {
    const d = await get("/api/meta", { cid: it.cid });
    if (seq !== detailsSeq) return;
    $("d-notes").innerHTML = (d.fields || []).map((f) => {
      const id = `note-${f.field}`;
      const long = f.field === "description" || f.field === "comment";
      const hint = f.field === "tags" ? "Separate tags with commas" : "";
      return `<div class="field"><label for="${id}">${esc(f.label)}<span class="saved" id="${id}-s"></span></label>
        ${long
          ? `<textarea id="${id}" data-field="${f.field}">${esc(f.value)}</textarea>`
          : `<input id="${id}" data-field="${f.field}" value="${esc(f.value)}" placeholder="${hint}">`}
      </div>`;
    }).join("");
    $("d-notes").querySelectorAll("[data-field]").forEach((el) => {
      const original = el.value;
      el.addEventListener("blur", async () => {
        if (el.value === el.defaultValue && el.value === original) return;
        const mark = $(`${el.id}-s`);
        try {
          await act("/api/annotate", { cid: it.cid, field: el.dataset.field, value: el.value });
          el.defaultValue = el.value;
          if (mark) { mark.textContent = "Saved"; setTimeout(() => (mark.textContent = ""), 1800); }
          if (el.dataset.field === "tags") loadLibraries();
        } catch (e) { if (mark) mark.textContent = e.message; }
      });
    });
  } catch (e) {
    if (seq === detailsSeq) $("d-notes").innerHTML = `<span class="hint">${esc(e.message)}</span>`;
  }
}

function wireDetailButtons(root) {
  root.querySelectorAll("[data-do]").forEach((b) => {
    b.onclick = () => command(b.dataset.do);
  });
}

/* ---------------------------------------------------------------------------
   Commands, shared by the command bar, the menu, the pane and the keyboard
   --------------------------------------------------------------------------- */

async function command(name) {
  const sel = selectedItems();
  const one = sel.length === 1 ? sel[0] : null;
  try {
    switch (name) {
      case "open":     if (one) await openItem(one); break;
      case "openwith": if (one) await act("/api/openwith", { cid: one.cid }); break;
      case "inside":   if (one) go({ type: "item", cid: one.cid, name: one.name,
                                     from: fromLens(), folder: one.folder }); break;
      case "location": if (one) await act("/api/reveal", { cid: one.cid }); break;
      case "rename":   if (one) beginRename(one); break;
      case "copy":     if (sel.length) await copyPaths(sel); break;
      case "tag":      if (sel.length) await tagItems(sel); break;
    }
  } catch (e) {
    toast(e.message);
  }
}

/* Where an item was reached from, so Up can return there. */
function fromLens() {
  return state.loc.type === "group" ? state.loc.lens : null;
}

/* Open works as it does in Explorer: the file opens in its app. Something
   runnable is revealed in its folder instead, never launched from here. */
async function openItem(item) {
  if (!item) return;
  const r = await act("/api/open", { cid: item.cid });
  if (r.revealed) toast("Programs are shown in their folder rather than run from HELIX.");
}

async function copyPaths(items) {
  const text = items.map((it) => it.source.replace(/\//g, "\\")).join("\r\n");
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text; document.body.appendChild(ta); ta.select();
    document.execCommand("copy"); ta.remove();
  }
  toast(items.length === 1 ? "Path copied" : `${items.length} paths copied`);
}

/* ---------------------------------------------------------------------------
   Rename: edit the name in place, then confirm, because there is no undo
   --------------------------------------------------------------------------- */

function beginRename(item) {
  const host = $("view").querySelector(`[data-cid="${CSS.escape(item.cid)}"] .txt, [data-cid="${CSS.escape(item.cid)}"] .cap`);
  if (!host) return;
  const input = document.createElement("input");
  input.className = "renamebox";
  input.value = item.name;
  input.setAttribute("aria-label", "New name");
  host.replaceWith(input);
  input.focus();
  // Select the name but not the extension, as Explorer does.
  const dot = item.name.lastIndexOf(".");
  input.setSelectionRange(0, dot > 0 ? dot : item.name.length);

  let done = false;
  const finish = async (commit) => {
    if (done) return;
    done = true;
    const next = input.value.trim();
    if (!commit || !next || next === item.name) { renderItems(); return; }
    const ok = await confirmChange({
      title: "Rename this file?",
      detail: "The file is renamed on disk, and HELIX follows it.",
      from: item.name, to: next, confirm: "Rename",
    });
    if (!ok) { renderItems(); return; }
    try {
      const r = await act("/api/rename", { cid: item.cid, name: next });
      item.source = r.source;
      item.name = next;
      toast(`Renamed to ${next}`);
    } catch (e) {
      toast(e.message);
    }
    renderItems();
    renderDetails();
  };
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") finish(true);
    if (e.key === "Escape") finish(false);
  });
  input.addEventListener("blur", () => finish(true));
  input.addEventListener("click", (e) => e.stopPropagation());
}

/* A dialog in the shape Windows uses: title, body, then a footer of buttons.
   The safe choice has focus, so a stray Enter cannot commit anything. */
function confirmChange({ title, detail, from, to, confirm }) {
  return new Promise((resolve) => {
    const scrim = document.createElement("div");
    scrim.className = "scrim";
    scrim.innerHTML = `<div class="dialog" role="alertdialog" aria-modal="true" aria-labelledby="dlg-t">
      <div class="body-d">
        <h2 id="dlg-t">${esc(title)}</h2>
        <p>${esc(detail)}</p>
        <div class="change"><div class="from">${esc(from)}</div><div class="to">${esc(to)}</div></div>
        <div class="warning"><i class="ico">\uE7BA</i>
          <span><b>This can't be undone.</b> HELIX doesn't keep a history of
          changes yet, so there is nothing to reverse it with.</span></div>
      </div>
      <div class="foot">
        <button class="btn accent" data-a="go">${esc(confirm)}</button>
        <button class="btn" data-a="no">Cancel</button>
      </div></div>`;
    const close = (answer) => {
      scrim.remove();
      document.removeEventListener("keydown", onKey, true);
      resolve(answer);
    };
    const onKey = (e) => { if (e.key === "Escape") { e.stopPropagation(); close(false); } };
    scrim.addEventListener("click", (e) => {
      if (e.target === scrim) return close(false);
      const a = e.target.closest("[data-a]");
      if (a) close(a.dataset.a === "go");
    });
    document.addEventListener("keydown", onKey, true);
    document.body.appendChild(scrim);
    scrim.querySelector('[data-a="no"]').focus();
  });
}

/* Ask for a single value. Used for tags. */
function askFor({ title, detail, label, confirm }) {
  return new Promise((resolve) => {
    const scrim = document.createElement("div");
    scrim.className = "scrim";
    scrim.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="ask-t">
      <div class="body-d">
        <h2 id="ask-t">${esc(title)}</h2><p>${esc(detail)}</p>
        <input id="ask-v" aria-label="${esc(label)}" placeholder="${esc(label)}">
      </div>
      <div class="foot">
        <button class="btn accent" data-a="go">${esc(confirm)}</button>
        <button class="btn" data-a="no">Cancel</button>
      </div></div>`;
    const input = scrim.querySelector("#ask-v");
    const close = (value) => { scrim.remove(); resolve(value); };
    scrim.addEventListener("click", (e) => {
      if (e.target === scrim) return close(null);
      const a = e.target.closest("[data-a]");
      if (a) close(a.dataset.a === "go" ? input.value.trim() : null);
    });
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") close(input.value.trim());
      if (e.key === "Escape") close(null);
    });
    document.body.appendChild(scrim);
    input.focus();
  });
}

/* Tagging is how things get organised without moving them: add a tag to any
   selection and it becomes a library in the navigation pane. Adding never
   removes the tags an item already has. */
async function tagItems(items) {
  const tag = await askFor({
    title: items.length === 1 ? "Add a tag" : `Tag ${items.length} items`,
    detail: "Tagged items appear together under Tags. Nothing on disk moves.",
    label: "Tag name", confirm: "Add tag",
  });
  if (!tag) return;
  const clean = tag.replace(/,/g, " ").trim();
  for (const it of items) {
    const meta = await get("/api/meta", { cid: it.cid });
    const current = ((meta.fields || []).find((f) => f.field === "tags") || {}).value || "";
    const tags = current.split(",").map((t) => t.trim()).filter(Boolean);
    if (!tags.some((t) => t.toLowerCase() === clean.toLowerCase())) tags.push(clean);
    await act("/api/annotate", { cid: it.cid, field: "tags", value: tags.join(", ") });
  }
  toast(`Tagged ${items.length} item${items.length === 1 ? "" : "s"} "${clean}"`);
  await loadLibraries();
  renderDetails();
}

/* ---------------------------------------------------------------------------
   Menus
   --------------------------------------------------------------------------- */

function closeMenus() { document.querySelectorAll(".menu").forEach((m) => m.remove()); }

function popMenu(x, y, entries) {
  closeMenus();
  const menu = document.createElement("div");
  menu.className = "menu";
  menu.setAttribute("role", "menu");
  menu.innerHTML = entries.map((e, i) => e === "-" ? "<hr>"
    : `<button role="menuitem" data-i="${i}" ${e.disabled ? "disabled" : ""}>
         <i class="ico">${e.glyph || ""}</i><span>${esc(e.label)}</span>
         ${e.key ? `<span class="key">${esc(e.key)}</span>` : ""}</button>`).join("");
  document.body.appendChild(menu);
  const r = menu.getBoundingClientRect();
  menu.style.left = `${Math.min(x, innerWidth - r.width - 8)}px`;
  menu.style.top = `${Math.min(y, innerHeight - r.height - 8)}px`;
  menu.querySelectorAll("button").forEach((b) => {
    b.onclick = () => { closeMenus(); entries[+b.dataset.i].run(); };
  });
  const first = menu.querySelector("button:not(:disabled)");
  if (first) first.focus();
}

function showMenu(x, y) {
  const n = state.selected.size;
  popMenu(x, y, [
    { label: "Open", glyph: "\uE8E5", key: "Enter", disabled: n !== 1, run: () => command("open") },
    { label: "Open with…", glyph: "", disabled: n !== 1, run: () => command("openwith") },
    { label: "Show contents", glyph: "\uE8B5", disabled: n !== 1, run: () => command("inside") },
    { label: "Show in folder", glyph: "\uE838", disabled: n !== 1, run: () => command("location") },
    "-",
    { label: "Rename", glyph: "\uE8AC", key: "F2", disabled: n !== 1, run: () => command("rename") },
    { label: n > 1 ? "Copy paths" : "Copy path", glyph: "\uE8C8", key: "Ctrl+Shift+C", run: () => command("copy") },
    { label: "Add a tag…", glyph: "\uE8EC", run: () => command("tag") },
  ]);
}

function sortMenu(anchor) {
  const r = anchor.getBoundingClientRect();
  const mark = (k) => (state.sort.key === k ? "\uE73E" : "");
  popMenu(r.left, r.bottom + 4, [
    ...COLUMNS.map((c) => ({ label: c.label, glyph: mark(c.key), run: () => setSort(c.key) })),
    "-",
    { label: "Ascending", glyph: state.sort.dir > 0 ? "\uE73E" : "",
      run: () => { state.sort.dir = 1; renderItems(); } },
    { label: "Descending", glyph: state.sort.dir < 0 ? "\uE73E" : "",
      run: () => { state.sort.dir = -1; renderItems(); } },
  ]);
}

function viewMenu(anchor) {
  const r = anchor.getBoundingClientRect();
  const pick = (v) => { state.view = v; localStorage.setItem("helix.view", v); render(); };
  popMenu(r.left, r.bottom + 4, [
    { label: "Details", glyph: state.view === "details" ? "\uE73E" : "\uE8FD", run: () => pick("details") },
    { label: "Large icons", glyph: state.view === "tiles" ? "\uE73E" : "\uECA5", run: () => pick("tiles") },
    "-",
    { label: "Details pane", glyph: state.details ? "\uE73E" : "", key: "Alt+Shift+P", run: toggleDetails },
  ]);
}

function toggleDetails() {
  state.details = !state.details;
  localStorage.setItem("helix.details", state.details ? "1" : "0");
  $("body").classList.toggle("no-details", !state.details);
  $("c-details").setAttribute("aria-pressed", state.details);
  renderDetails();
}

/* ---------------------------------------------------------------------------
   Render and start-up
   --------------------------------------------------------------------------- */

function render() {
  closeMenus();
  updateHistoryButtons();
  renderAddress();
  renderNav();
  updateCommands();
  const loc = state.loc;
  if (loc.type === "home") renderHome();
  else if (loc.type === "item") loadInside(loc);
  else loadItems();
  renderDetails();
  document.title = loc.type === "home" ? "HELIX"
    : loc.type === "search" ? `"${loc.q}" - HELIX`
    : loc.type === "group" ? `${lensName(loc.lens)} - HELIX`
    : `${loc.name} - HELIX`;
}

function wireChrome() {
  $("back").onclick = goBack;
  $("forward").onclick = goForward;
  $("up").onclick = goUp;
  $("refresh").onclick = () => { loadLibraries(); render(); };

  $("c-open").onclick = () => command("open");
  $("c-rename").onclick = () => command("rename");
  $("c-copy").onclick = () => command("copy");
  $("c-location").onclick = () => command("location");
  $("c-tag").onclick = () => command("tag");
  $("c-sort").onclick = (e) => sortMenu(e.currentTarget);
  $("c-view").onclick = (e) => viewMenu(e.currentTarget);
  $("c-details").onclick = toggleDetails;
  $("c-related").onclick = () => {
    state.related = !state.related;
    localStorage.setItem("helix.related", state.related ? "1" : "0");
    $("c-related").setAttribute("aria-pressed", state.related);
    if (state.loc.type === "search") loadItems();
  };

  // Typing searches as you go. Successive keystrokes replace one history
  // entry rather than filling Back with every letter.
  let timer = null;
  $("q").addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const q = $("q").value.trim();
      if (!q) return;
      const replacing = state.loc.type === "search";
      go({ type: "search", q }, { push: !replacing });
      $("q").value = q;
    }, 280);
  });
  $("q").addEventListener("keydown", (e) => {
    if (e.key === "Enter") { clearTimeout(timer); const q = $("q").value.trim(); if (q) go({ type: "search", q }); }
    if (e.key === "Escape") { $("q").value = ""; $("q").blur(); }
    if (e.key === "ArrowDown") { e.preventDefault(); $("view").focus(); moveSelection(1); }
  });

  document.addEventListener("click", (e) => {
    if (!e.target.closest(".menu") && !e.target.closest("#c-sort") && !e.target.closest("#c-view")) closeMenus();
  });
  $("view").addEventListener("click", (e) => {
    if (!e.target.closest("[data-cid]") && !e.target.closest("th")) clearSelection();
  });
  $("view").addEventListener("contextmenu", (e) => {
    if (!e.target.closest("[data-cid]")) e.preventDefault();
  });

  document.addEventListener("keydown", (e) => {
    const typing = e.target.matches("input, textarea");
    if (e.altKey && e.key === "ArrowLeft") { e.preventDefault(); return goBack(); }
    if (e.altKey && e.key === "ArrowRight") { e.preventDefault(); return goForward(); }
    if (e.altKey && e.key === "ArrowUp") { e.preventDefault(); return goUp(); }
    if (e.altKey && e.shiftKey && e.key.toLowerCase() === "p") { e.preventDefault(); return toggleDetails(); }
    if ((e.ctrlKey && (e.key === "e" || e.key === "f")) || e.key === "F3") {
      e.preventDefault(); $("q").focus(); $("q").select(); return;
    }
    if (e.key === "F5") { e.preventDefault(); loadLibraries(); return render(); }
    if (typing) return;
    if (e.key === "Escape") { closeMenus(); return clearSelection(); }
    if (e.key === "Backspace") { e.preventDefault(); return goBack(); }
    if (e.key === "F2") { e.preventDefault(); return command("rename"); }
    if (e.key === "Enter") { e.preventDefault(); return command("open"); }
    if (e.ctrlKey && e.key.toLowerCase() === "a") { e.preventDefault(); return selectAll(); }
    if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "c") { e.preventDefault(); return command("copy"); }
    if (e.key === "ArrowDown") { e.preventDefault(); return moveSelection(1); }
    if (e.key === "ArrowUp") { e.preventDefault(); return moveSelection(-1); }
    if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      e.preventDefault();
      const el = $("view").querySelector("[data-cid].sel");
      if (el) { const r = el.getBoundingClientRect(); showMenu(r.left + 40, r.bottom); }
    }
  });
}

async function start() {
  $("body").classList.toggle("no-details", !state.details);
  $("c-details").setAttribute("aria-pressed", state.details);
  $("c-related").setAttribute("aria-pressed", state.related);
  wireChrome();
  render();
  await loadLibraries();
  if (state.loc.type === "home") renderHome();
}

start();
