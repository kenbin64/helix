/**
 * views/sync.js — Device sync + file ingest.
 *
 * Left panel: QR-based device-to-device sync.
 *   "Show QR" → calls cmd_sync_qr → displays ASCII QR code.
 *   Server runs on background thread; one delta accepted then closes.
 *
 * Right panel: Ingest local files/folders.
 *   Path input + "Ingest" button → cmd_ingest_path.
 */

export class SyncView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-sync">
        <!-- Device sync -->
        <div class="sync-device">
          <h2>Device Sync</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6;">
            Show this QR code on the receiving device. The other device scans it
            and pushes its delta. One transfer per session.
          </p>
          <div class="btn-row">
            <button class="primary" id="btn-qr">Show QR</button>
            <span id="sync-status" style="font-size:11px; color:var(--text-dim);"></span>
          </div>
          <div class="qr-frame" id="qr-frame">
            <span class="qr-placeholder">Press "Show QR" to begin.</span>
          </div>
          <div id="qr-info" style="font-size:10px; font-family:var(--mono); color:var(--text-dim); margin-top:8px; word-break:break-all;"></div>
        </div>

        <!-- Ingest -->
        <div class="sync-email">
          <h2>Ingest Files</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6;">
            Ingest a local file or folder into the vault. All text content
            is indexed for full-text search.
          </p>
          <div class="field-row">
            <label>Path</label>
            <input id="ingest-path" type="text" placeholder="/path/to/file-or-folder">
          </div>
          <div class="btn-row">
            <button class="primary" id="btn-ingest">Ingest</button>
          </div>
          <div id="ingest-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>

          <hr style="border:none; border-top:1px solid var(--border); margin: 16px 0;">

          <h2>Bookmarks</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6; margin-bottom:8px;">
            Save a named shortcut to a command or query.
          </p>
          <div class="field-row">
            <label>Name</label>
            <input id="bm-name" type="text" placeholder="my-search">
          </div>
          <div class="field-row">
            <label>Command</label>
            <input id="bm-cmd" type="text" placeholder="search social://bluesky --limit 20">
          </div>
          <div class="btn-row">
            <button class="action" id="btn-bm-add">Save Bookmark</button>
            <button class="action" id="btn-bm-list">List</button>
          </div>
          <div id="bm-result" style="font-size:11px; color:var(--accent); min-height:16px; margin-top:6px;"></div>
          <ul id="bm-list-out" style="font-size:11px; font-family:var(--mono); list-style:none; margin-top:8px;"></ul>
        </div>
      </div>`;

    this._c.querySelector('#btn-qr').addEventListener('click', () => this._doQr());
    this._c.querySelector('#btn-ingest').addEventListener('click', () => this._doIngest());
    this._c.querySelector('#btn-bm-add').addEventListener('click', () => this._doBookmarkAdd());
    this._c.querySelector('#btn-bm-list').addEventListener('click', () => this._doBookmarkList());

    // Enter on ingest path field
    this._c.querySelector('#ingest-path').addEventListener('keydown', e => {
      if (e.key === 'Enter') this._doIngest();
    });
  }

  unmount() { }

  async _doQr() {
    const btn = this._c.querySelector('#btn-qr');
    const frame = this._c.querySelector('#qr-frame');
    const info = this._c.querySelector('#qr-info');
    const status = this._c.querySelector('#sync-status');

    btn.disabled = true;
    status.textContent = 'Starting server…';
    frame.innerHTML = '<span class="spinner"></span>';

    try {
      const session = await this._h.syncQr(this._s.vault);

      // Parse QR JSON for a readable summary
      let summary = `port: ${session.port}`;
      try {
        const qt = JSON.parse(session.qr_json);
        summary = `${qt.ip}:${qt.port}  nonce: ${qt.nonce?.slice(0, 8)}…`;
      } catch { /* use port fallback */ }

      frame.innerHTML = `<pre class="qr-ascii">${esc(session.qr_ascii)}</pre>`;
      info.textContent = summary;
      status.textContent = 'Waiting for peer…';
      this._sb.msg('QR ready. Scan from peer device.');
      btn.disabled = false;
    } catch (err) {
      frame.innerHTML = `<span class="qr-placeholder">Error: ${esc(String(err))}</span>`;
      status.textContent = '';
      btn.disabled = false;
      this._sb.msg(`Sync error: ${err}`);
    }
  }

  async _doIngest() {
    const path = this._c.querySelector('#ingest-path').value.trim();
    const resultEl = this._c.querySelector('#ingest-result');
    if (!path) { this._sb.msg('Enter a path.'); return; }

    const btn = this._c.querySelector('#btn-ingest');
    btn.disabled = true;
    resultEl.textContent = '';
    try {
      const n = await this._h.ingestPath(this._s.vault, path);
      resultEl.textContent = `Ingested ${n} file${n !== 1 ? 's' : ''}.`;
      this._sb.msg(`Ingested ${n} entries.`);
    } catch (err) {
      resultEl.textContent = `Error: ${err}`;
      this._sb.msg(`Ingest error: ${err}`);
    } finally {
      btn.disabled = false;
    }
  }

  async _doBookmarkAdd() {
    const name = this._c.querySelector('#bm-name').value.trim();
    const command = this._c.querySelector('#bm-cmd').value.trim();
    const resultEl = this._c.querySelector('#bm-result');
    if (!name || !command) { this._sb.msg('Enter name and command.'); return; }
    try {
      await this._h.bookmarkAdd(this._s.vault, name, command);
      resultEl.textContent = `Saved: ${name}`;
      this._sb.msg(`Bookmark '${name}' saved.`);
    } catch (err) {
      resultEl.textContent = `Error: ${err}`;
    }
  }

  async _doBookmarkList() {
    const listEl = this._c.querySelector('#bm-list-out');
    try {
      const bms = await this._h.bookmarkList(this._s.vault);
      if (!bms.length) {
        listEl.innerHTML = '<li style="color:var(--text-dim)">No bookmarks yet.</li>';
        return;
      }
      listEl.innerHTML = bms
        .map(b => `<li><span style="color:var(--accent)">${esc(b.x)}</span>  ${esc(b.z)}</li>`)
        .join('');
    } catch (err) {
      this._sb.msg(`Bookmark list error: ${err}`);
    }
  }
}

function esc(str) {
  return String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}
