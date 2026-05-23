/**
 * views/search.js — Full-text search view.
 *
 * Layout: query bar at top, results table below (namespace | snippet | matches).
 * Click a row → slide-in detail panel shows full CID, source, and text.
 */

export class SearchView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
    this._hits = [];
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-search">
        <div class="search-bar">
          <input id="q" type="text" placeholder="Search vault…" autocomplete="off" spellcheck="false">
          <button class="primary" id="btn-search">Search</button>
        </div>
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

    this._onSearch = () => this._doSearch();
    this._onKey = e => { if (e.key === 'Enter') this._doSearch(); };

    this._btnEl.addEventListener('click', this._onSearch);
    this._qEl.addEventListener('keydown', this._onKey);
    this._qEl.focus();
  }

  unmount() {
    this._btnEl?.removeEventListener('click', this._onSearch);
    this._qEl?.removeEventListener('keydown', this._onKey);
  }

  async _doSearch() {
    const q = this._qEl.value.trim();
    if (!q) return;
    this._p.close();
    this._btnEl.disabled = true;
    this._btnEl.innerHTML = '<span class="spinner"></span>';
    try {
      this._hits = await this._h.search(this._s.vault, q);
      this._render();
      this._sb.msg(`${this._hits.length} result${this._hits.length !== 1 ? 's' : ''}`);
    } catch (err) {
      this._sb.msg(`Search error: ${err}`);
    } finally {
      this._btnEl.disabled = false;
      this._btnEl.textContent = 'Search';
    }
  }

  _render() {
    if (this._hits.length === 0) {
      this._tbl.style.display = 'none';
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
