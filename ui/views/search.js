/**
 * views/search.js — Full-text search view with oracle Ask mode.
 *
 * Two modes toggled by the user:
 *   Search mode — FTS5 over vault (cmd_nl_search with NL parsing).
 *   Ask mode    — vault-grounded oracle synthesis (cmd_oracle_ask).
 *                 x=vault entries, y=question, z=answer (z=x·y circuit).
 *
 * Layout: mode toggle + query bar at top, results/answer below.
 * Click a result row → slide-in detail panel.
 */

export class SearchView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
    this._hits = [];
    this._mode = 'search'; // 'search' | 'ask'
    this._oracleAvailable = false;
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-search">
        <div class="search-bar">
          <div class="mode-toggle" id="mode-toggle" title="Toggle Search / Ask mode">
            <button class="mode-btn active" data-mode="search" id="btn-mode-search">Search</button>
            <button class="mode-btn" data-mode="ask" id="btn-mode-ask">
              Ask
              <span class="oracle-dot" id="oracle-dot" title="Oracle unavailable"></span>
            </button>
          </div>
          <input id="q" type="text" placeholder="Search vault…" autocomplete="off" spellcheck="false">
          <button class="primary" id="btn-search">Search</button>
        </div>
        <div id="oracle-answer" class="oracle-answer" style="display:none"></div>
        <div class="results-table-wrap" id="results-wrap">
          <div class="empty-state" id="empty">Type a query and press Search or Enter.</div>
          <table class="results" id="results-tbl" style="display:none">
            <thead>
              <tr>
                <th class="cell-ns">Namespace</th>
                <th class="cell-snip">Snippet</th>
                <th class="cell-n">Hits</th>
              </tr>
            </thead>
            <tbody id="results-body"></tbody>
          </table>
        </div>
      </div>`;

    this._qEl = this._c.querySelector('#q');
    this._btnEl = this._c.querySelector('#btn-search');
    this._tbl = this._c.querySelector('#results-tbl');
    this._body = this._c.querySelector('#results-body');
    this._empty = this._c.querySelector('#empty');
    this._answerEl = this._c.querySelector('#oracle-answer');
    this._dotEl = this._c.querySelector('#oracle-dot');

    this._onSearch = () => this._doSearch();
    this._onKey = e => { if (e.key === 'Enter') this._doSearch(); };

    this._btnEl.addEventListener('click', this._onSearch);
    this._qEl.addEventListener('keydown', this._onKey);

    // Mode toggle
    this._c.querySelectorAll('.mode-btn').forEach(btn => {
      btn.addEventListener('click', () => this._setMode(btn.dataset.mode));
    });

    this._qEl.focus();
    this._probeOracle();
  }

  unmount() {
    this._btnEl?.removeEventListener('click', this._onSearch);
    this._qEl?.removeEventListener('keydown', this._onKey);
  }

  _setMode(mode) {
    this._mode = mode;
    this._c.querySelectorAll('.mode-btn').forEach(btn => {
      btn.classList.toggle('active', btn.dataset.mode === mode);
    });
    const q = this._c.querySelector('#q');
    if (q) {
      q.placeholder = mode === 'ask'
        ? 'Ask your vault a question…'
        : 'Search vault…';
    }
    const btn = this._c.querySelector('#btn-search');
    if (btn) btn.textContent = mode === 'ask' ? 'Ask' : 'Search';
    this._answerEl.style.display = 'none';
  }

  async _probeOracle() {
    try {
      const available = await this._h.oracleAvailable();
      this._oracleAvailable = available;
      if (this._dotEl) {
        this._dotEl.classList.toggle('oracle-dot--online', available);
        this._dotEl.title = available ? 'Oracle online (Ollama)' : 'Oracle offline — Ask returns vault hits only';
      }
    } catch (_) {
      // probe failures are silent
    }
  }

  async _doSearch() {
    const q = this._qEl.value.trim();
    if (!q) return;
    this._p.close();
    this._btnEl.disabled = true;
    this._btnEl.innerHTML = '<span class="spinner"></span>';
    this._answerEl.style.display = 'none';

    try {
      if (this._mode === 'ask') {
        await this._doAsk(q);
      } else {
        await this._doNlSearch(q);
      }
    } catch (err) {
      this._sb.msg(`Error: ${err}`);
    } finally {
      this._btnEl.disabled = false;
      this._btnEl.textContent = this._mode === 'ask' ? 'Ask' : 'Search';
    }
  }

  async _doNlSearch(q) {
    this._hits = await this._h.nlSearch(this._s.vault, q);
    this._render();
    this._sb.msg(`${this._hits.length} result${this._hits.length !== 1 ? 's' : ''}`);
  }

  async _doAsk(q) {
    const result = await this._h.oracleAsk(this._s.vault, q);
    this._hits = result.hits || [];
    this._render();

    if (result.answer) {
      // z rendered: oracle answer with source confidence
      const pct = Math.round((result.confidence || 0) * 100);
      this._answerEl.innerHTML = `
        <div class="oracle-header">
          <span class="oracle-model">${esc(result.model)}</span>
          <span class="oracle-confidence" title="Fraction of context entries cited">${pct}% cited</span>
        </div>
        <div class="oracle-text">${esc(result.answer)}</div>`;
      this._answerEl.style.display = '';
      this._sb.msg(`Oracle answered · ${this._hits.length} context hit${this._hits.length !== 1 ? 's' : ''}`);
    } else {
      // Fallback: no synthesis, Ollama offline
      this._sb.msg(`${this._hits.length} vault hit${this._hits.length !== 1 ? 's' : ''} (oracle offline)`);
    }
  }

  _render() {
    if (this._hits.length === 0) {
      this._tbl.style.display = 'none';
      this._empty.style.display = '';
      this._empty.textContent = 'No results.';
      return;
    }
    this._empty.style.display = 'none';
    this._tbl.style.display = '';

    this._body.innerHTML = this._hits.map((h, i) => `
      <tr data-i="${i}">
        <td class="cell-ns mono">${esc(h.source)}</td>
        <td class="cell-snip">${esc(h.snippet)}</td>
        <td class="cell-n">${h.matches}</td>
      </tr>`).join('');

    this._body.querySelectorAll('tr').forEach(tr => {
      tr.addEventListener('click', () => {
        this._body.querySelectorAll('tr').forEach(r => r.classList.remove('selected'));
        tr.classList.add('selected');
        this._showDetail(this._hits[+tr.dataset.i]);
      });
    });
  }

  _showDetail(hit) {
    this._p.open(`
      <button class="panel-close" id="pc" title="Close" aria-label="Close panel">✕</button>
      <div class="panel-source">${esc(hit.source)}</div>
      <div class="panel-cid mono">${esc(hit.cid)}</div>
      <div class="panel-text">${esc(hit.snippet)}</div>`);
    document.getElementById('pc')?.addEventListener('click', () => this._p.close());
  }
}

function esc(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

return;
    }
this._empty.style.display = 'none';
this._tbl.style.display = '';

this._body.innerHTML = this._hits.map((h, i) => `
      <tr data-i="${i}">
        <td class="cell-ns mono">${esc(h.source)}</td>
        <td class="cell-snip">${esc(h.snippet)}</td>
        <td class="cell-n">${h.matches}</td>
      </tr>`).join('');

this._body.querySelectorAll('tr').forEach(tr => {
  tr.addEventListener('click', () => {
    this._body.querySelectorAll('tr').forEach(r => r.classList.remove('selected'));
    tr.classList.add('selected');
    this._showDetail(this._hits[+tr.dataset.i]);
  });
});
  }

_showDetail(hit) {
  this._p.open(`
      <button class="panel-close" id="pc" title="Close" aria-label="Close panel">✕</button>
      <div class="panel-source">${esc(hit.source)}</div>
      <div class="panel-cid mono">${esc(hit.cid)}</div>
      <div class="panel-text">${esc(hit.snippet)}</div>`);
  document.getElementById('pc')?.addEventListener('click', () => this._p.close());
}
}

function esc(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}
