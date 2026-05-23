/**
 * views/settings.js — Vault path, identity, platform credentials.
 *
 * Sections:
 *   1. Vault — path field + reload identity.
 *   2. Identity — display handle (read-only).
 *   3. Bluesky — connect (handle + app password).
 *   4. Mastodon — connect (instance + handle + access token).
 */

export class SettingsView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-settings">

        <div class="settings-section">
          <h2>Vault</h2>
          <div class="field-row">
            <label>Vault path</label>
            <input id="vault-path" type="text" value="${esc(this._s.vault)}" spellcheck="false">
          </div>
          <div class="btn-row">
            <button class="primary" id="btn-vault-save">Apply</button>
          </div>
          <div id="vault-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>
        </div>

        <div class="settings-section">
          <h2>Identity</h2>
          <div class="field-row">
            <label>Handle</label>
            <div class="handle-display" id="handle-display">${esc(this._s.handle || '—')}</div>
          </div>
          <div class="btn-row">
            <button class="action" id="btn-refresh-id">Refresh</button>
          </div>
        </div>

        <div class="settings-section">
          <h2>Bluesky</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6; margin-bottom:4px;">
            Generate an app password at
            <a href="https://bsky.app/settings/app-passwords" target="_blank">bsky.app/settings</a>.
          </p>
          <div class="field-row">
            <label>Handle</label>
            <input id="bsky-handle" type="text" placeholder="you.bsky.social">
          </div>
          <div class="field-row">
            <label>App password</label>
            <input id="bsky-pw" type="password" placeholder="xxxx-xxxx-xxxx-xxxx" autocomplete="off">
          </div>
          <div class="btn-row">
            <button class="primary" id="btn-bsky-connect">Connect</button>
          </div>
          <div id="bsky-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>
        </div>

        <div class="settings-section">
          <h2>Mastodon</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6; margin-bottom:4px;">
            Generate an access token in your instance's
            Settings → Development → New application.
          </p>
          <div class="field-row">
            <label>Instance</label>
            <input id="masto-instance" type="text" placeholder="mastodon.social">
          </div>
          <div class="field-row">
            <label>Handle</label>
            <input id="masto-handle" type="text" placeholder="username">
          </div>
          <div class="field-row">
            <label>Access token</label>
            <input id="masto-token" type="password" placeholder="your_access_token" autocomplete="off">
          </div>
          <div class="btn-row">
            <button class="primary" id="btn-masto-connect">Connect</button>
          </div>
          <div id="masto-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>
        </div>

      </div>`;

    this._c.querySelector('#btn-vault-save').addEventListener('click', () => this._saveVault());
    this._c.querySelector('#btn-refresh-id').addEventListener('click', () => this._refreshId());
    this._c.querySelector('#btn-bsky-connect').addEventListener('click', () => this._connectBsky());
    this._c.querySelector('#btn-masto-connect').addEventListener('click', () => this._connectMasto());
  }

  unmount() { }

  _saveVault() {
    const newPath = this._c.querySelector('#vault-path').value.trim();
    const resultEl = this._c.querySelector('#vault-result');
    if (!newPath) return;
    this._s.setVault(newPath);
    resultEl.textContent = `Vault set to: ${newPath}`;
    this._sb.msg('Vault updated.');
    // Refresh identity display
    this._s.refreshIdentity().then(() => {
      this._c.querySelector('#handle-display').textContent = this._s.handle || '—';
    });
  }

  async _refreshId() {
    try {
      await this._s.refreshIdentity();
      this._c.querySelector('#handle-display').textContent = this._s.handle || '—';
      this._sb.msg('Identity refreshed.');
    } catch (err) {
      this._sb.msg(`Identity error: ${err}`);
    }
  }

  async _connectBsky() {
    const handle = this._c.querySelector('#bsky-handle').value.trim();
    const pw = this._c.querySelector('#bsky-pw').value.trim();
    const resultEl = this._c.querySelector('#bsky-result');
    if (!handle || !pw) { this._sb.msg('Enter handle and app password.'); return; }

    const btn = this._c.querySelector('#btn-bsky-connect');
    btn.disabled = true;
    resultEl.textContent = '';
    try {
      const msg = await this._h.connectBluesky(this._s.vault, handle, pw);
      resultEl.textContent = msg;
      this._sb.msg(msg);
      this._c.querySelector('#bsky-pw').value = '';
    } catch (err) {
      resultEl.textContent = `Error: ${err}`;
      this._sb.msg(`Connect failed: ${err}`);
    } finally {
      btn.disabled = false;
    }
  }

  async _connectMasto() {
    const instance = this._c.querySelector('#masto-instance').value.trim();
    const handle = this._c.querySelector('#masto-handle').value.trim();
    const token = this._c.querySelector('#masto-token').value.trim();
    const resultEl = this._c.querySelector('#masto-result');
    if (!instance || !handle || !token) { this._sb.msg('Enter instance, handle, and token.'); return; }

    const btn = this._c.querySelector('#btn-masto-connect');
    btn.disabled = true;
    resultEl.textContent = '';
    try {
      const msg = await this._h.connectMastodon(this._s.vault, instance, handle, token);
      resultEl.textContent = msg;
      this._sb.msg(msg);
      this._c.querySelector('#masto-token').value = '';
    } catch (err) {
      resultEl.textContent = `Error: ${err}`;
      this._sb.msg(`Connect failed: ${err}`);
    } finally {
      btn.disabled = false;
    }
  }
}

function esc(str) {
  return String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
