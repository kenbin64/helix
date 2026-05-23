/**
 * views/search.js — ManifoldSearch: 3D cognitive manifold view.
 *
 * Thin host for ManifoldSurface (WebGL2). The canvas fills the full view.
 * A floating lens bar at the bottom centre accepts queries.
 *
 * z = x·y circuit: x=vault entries, y=query (the lens), z=relevance (node depth).
 * Selecting a node: z becomes the next x — dimensional crossing via 1-0-1 bridge.
 * Camera never snaps; it traverses the SingleLine contact point between dimensions.
 *
 * Spatial coordinates are derived from source URI path segments — not a hierarchy.
 * car.engine.piston and boat.engine.piston cluster near each other because they
 * share the "engine" and "piston" dimensional axes, regardless of top-level domain.
 */

import { ManifoldSurface } from '../manifold.js';

export class SearchView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
    this._manifold = null;
    this._mode = 'search';  // 'search' | 'ask'
    this._oracleOnline = false;
    this._debounce = null;
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-manifold">
        <canvas class="manifold-gl"     id="m-gl"></canvas>
        <canvas class="manifold-labels" id="m-lbl"></canvas>
        <div class="manifold-lens" id="m-lens">
          <span class="lens-icon" title="Cognitive manifold — z=x·y">◈</span>
          <input id="m-q" type="text" autocomplete="off" spellcheck="false"
                 placeholder="Move the lens through your vault…">
          <button class="lens-mode-btn" id="m-mode" title="Toggle Search / Ask">Search</button>
          <span class="lens-oracle-dot" id="m-dot" title="Oracle offline"></span>
        </div>
      </div>`;

    const glc = this._c.querySelector('#m-gl');
    const lbc = this._c.querySelector('#m-lbl');
    this._manifold = new ManifoldSurface(glc, lbc);
    this._manifold.onNodeSelect(n => this._onNodeSelect(n));

    const q = this._c.querySelector('#m-q');
    const modeBtn = this._c.querySelector('#m-mode');

    // Live lens repositioning on each keystroke (debounced)
    q.addEventListener('input', () => {
      this._manifold.setLensText(q.value);
      clearTimeout(this._debounce);
      this._debounce = setTimeout(() => {
        const t = q.value.trim();
        if (t.length >= 2) this._doSearch(t);
        else if (t.length === 0) this._loadInitial();
      }, 380);
    });

    q.addEventListener('keydown', e => {
      if (e.key === 'Enter') {
        clearTimeout(this._debounce);
        this._doSearch(q.value.trim());
      }
    });

    modeBtn.addEventListener('click', () => {
      this._mode = this._mode === 'search' ? 'ask' : 'search';
      modeBtn.textContent = this._mode === 'search' ? 'Search' : 'Ask';
      modeBtn.classList.toggle('lens-mode-ask', this._mode === 'ask');
    });

    q.focus();
    this._probeOracle();

    // Populate the manifold with all vault entries immediately — the cube is always on.
    // The lens (y) modulates relevance; it does not replace entries.
    this._loadInitial();
  }

  /** Load all vault entries into the manifold so the 3D cube is populated on startup. */
  async _loadInitial() {
    try {
      const rows = await this._h.manifestSince(this._s.vault, 0);
      if (!rows || rows.length === 0) return;
      // ManifestRowDto: { y: source, x: cid, timestamp_ms }
      // → SearchHitDto shape: { cid, source, snippet, matches }
      // All entries start with equal weight (matches=1); the lens highlights later.
      const hits = rows.slice(0, 250).map(r => ({
        cid: r.x,
        source: r.y,
        // Use the last non-empty path segment as the label so hover shows something readable.
        snippet: r.y.split(/[/\\?#]/).filter(Boolean).pop() || r.y,
        matches: 1,
      }));
      this._manifold.setNodes(hits);
      this._sb.msg(`${hits.length} entr${hits.length !== 1 ? 'ies' : 'y'} in vault`);
    } catch (_) {
      // New or empty vault — the manifold empty-state hint is already drawn.
    }
  }

  unmount() {
    clearTimeout(this._debounce);
    this._manifold?.dispose();
    this._manifold = null;
    this._p.close();
  }

  async _probeOracle() {
    try {
      this._oracleOnline = await this._h.oracleAvailable();
      const dot = this._c.querySelector('#m-dot');
      if (dot) {
        dot.classList.toggle('lens-oracle-dot--online', this._oracleOnline);
        dot.title = this._oracleOnline ? 'Oracle online (Ollama)' : 'Oracle offline';
      }
    } catch (_) { /* silent */ }
  }

  async _doSearch(q) {
    if (!q) { this._loadInitial(); return; }
    this._manifold.setLensText(q);
    try {
      if (this._mode === 'ask' && this._oracleOnline) {
        const result = await this._h.oracleAsk(this._s.vault, q);
        this._manifold.setNodes(result.hits || []);
        if (result.answer) this._manifold.setOracleAnswer(result);
        this._sb.msg(`Oracle · ${result.hits?.length || 0} context nodes`);
        return;
      }

      // Try NL search; fall back to basic FTS if the NL parser strips all terms.
      let hits;
      try {
        hits = await this._h.nlSearch(this._s.vault, q);
      } catch (_nlErr) {
        // NL parse produced empty terms or an FTS error — try raw search.
        hits = await this._h.search(this._s.vault, q, 20);
      }

      if (hits.length > 0) {
        this._manifold.setNodes(hits);
        this._sb.msg(`${hits.length} node${hits.length !== 1 ? 's' : ''} matched`);
      } else {
        // No matches — keep existing nodes visible, just dim them via setLensText.
        this._sb.msg('No matches — lens through vault');
        this._loadInitial();
      }
    } catch (err) {
      this._sb.msg(`Search error: ${err}`);
      this._loadInitial();  // restore the cube so the user isn't left with nothing
    }
  }

  // Node selected in manifold — z becomes the next x (dimensional crossing)
  _onNodeSelect(n) {
    if (n.type === 'oracle' && n.answer) {
      const pct = Math.round((n.answer.confidence || 0) * 100);
      this._p.open(`
        <button class="panel-close" id="pc" title="Close" aria-label="Close panel">✕</button>
        <div class="panel-source">${esc(n.answer.model)} · ${pct}% cited</div>
        <div class="panel-cid mono">oracle://mind</div>
        <div class="panel-text">${esc(n.answer.answer)}</div>`);
    } else {
      this._p.open(`
        <button class="panel-close" id="pc" title="Close" aria-label="Close panel">✕</button>
        <div class="panel-source">${esc(n.source)}</div>
        <div class="panel-cid mono">${esc(n.id)}</div>
        <div class="panel-text">${esc(n.label)}</div>`);
    }
    document.getElementById('pc')?.addEventListener('click', () => this._p.close());
  }
}

function esc(s) {
  return String(s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

