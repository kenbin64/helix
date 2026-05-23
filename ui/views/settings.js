/**
 * views/settings.js — Vault path, identity, platform credentials.
 *
 * Sections:
 *   1. Vault — path field + reload identity.
 *   2. Identity — display handle (read-only).
 *   3. Bluesky — connect (handle + app password).
 *   4. Mastodon — connect (instance + handle + access token).
 *   5. Local Files — whitelist + blacklist editor.
 *   6. Vault Lock — enable/disable UI master-password lock.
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

        <div class="settings-section" id="section-local-files">
          <h2>Local Files</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6; margin-bottom:8px;">
            Only paths inside the whitelist can be ingested.
            Blacklist patterns override the whitelist.
            System directories are always protected.
          </p>

          <h3 class="settings-subheading">Allowed folders (whitelist)</h3>
          <ul id="whitelist-list" class="path-list" aria-label="Whitelisted folders"></ul>
          <div class="btn-row">
            <button class="action" id="btn-wl-add">+ Add folder</button>
            <button class="action" id="btn-wl-save">Save whitelist</button>
          </div>
          <div id="wl-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>

          <h3 class="settings-subheading" style="margin-top:16px;">Blocked patterns (blacklist)</h3>
          <ul id="blacklist-list" class="path-list" aria-label="Blacklisted patterns"></ul>
          <div class="btn-row">
            <button class="action" id="btn-bl-add">+ Add pattern</button>
            <button class="action" id="btn-bl-save">Save blacklist</button>
          </div>
          <div id="bl-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>
        </div>

        <div class="settings-section" id="section-vault-lock">
          <h2>Vault Lock</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6; margin-bottom:8px;">
            Set a master password to show a lock screen on startup.<br>
            <em>Note: this is a UI-level lock. Full file encryption requires
            building with the <code>sqlcipher</code> feature.</em>
          </p>
          <div id="vault-lock-status" style="font-size:12px; margin-bottom:10px;"></div>
          <div class="field-row" id="vault-lock-pw-row">
            <label>New password (min 4 chars)</label>
            <input id="vault-lock-pw" type="password" placeholder="master password" autocomplete="new-password">
          </div>
          <div class="btn-row">
            <button class="primary" id="btn-lock-enable">Enable lock</button>
            <button class="action" id="btn-lock-disable" style="display:none;">Remove lock</button>
          </div>
          <div id="lock-result" style="font-size:11px; color:var(--accent); min-height:16px;"></div>
        </div>

      </div>`;

    this._c.querySelector('#btn-vault-save').addEventListener('click', () => this._saveVault());
    this._c.querySelector('#btn-refresh-id').addEventListener('click', () => this._refreshId());
    this._c.querySelector('#btn-bsky-connect').addEventListener('click', () => this._connectBsky());
    this._c.querySelector('#btn-masto-connect').addEventListener('click', () => this._connectMasto());

    // Local files
    this._c.querySelector('#btn-wl-add').addEventListener('click', () => this._addListItem('whitelist-list'));
    this._c.querySelector('#btn-wl-save').addEventListener('click', () => this._saveWhitelist());
    this._c.querySelector('#btn-bl-add').addEventListener('click', () => this._addListItem('blacklist-list'));
    this._c.querySelector('#btn-bl-save').addEventListener('click', () => this._saveBlacklist());

    // Vault lock
    this._c.querySelector('#btn-lock-enable').addEventListener('click', () => this._enableLock());
    this._c.querySelector('#btn-lock-disable').addEventListener('click', () => this._disableLock());

    // Load async sections
    this._loadLocalFiles();
    this._loadLockStatus();
  }

  unmount() { }

  // ── Vault ──────────────────────────────────────────────────────────────────

  _saveVault() {
    const newPath = this._c.querySelector('#vault-path').value.trim();
    const resultEl = this._c.querySelector('#vault-result');
    if (!newPath) return;
    this._s.setVault(newPath);
    resultEl.textContent = `Vault set to: ${newPath}`;
    this._sb.msg('Vault updated.');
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

  // ── Bluesky ────────────────────────────────────────────────────────────────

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

  // ── Mastodon ───────────────────────────────────────────────────────────────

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

  // ── Local files ────────────────────────────────────────────────────────────

  async _loadLocalFiles() {
    try {
      const [wl, bl] = await Promise.all([
        this._h.getWhitelist(this._s.vault),
        this._h.getBlacklist(this._s.vault),
      ]);
      this._populateList('whitelist-list', wl);
      this._populateList('blacklist-list', bl);
    } catch { /* silently proceed */ }
  }

  _populateList(listId, items) {
    const ul = this._c.querySelector(`#${listId}`);
    if (!ul) return;
    ul.innerHTML = '';
    items.forEach(item => this._appendListItem(ul, item));
  }

  _appendListItem(ul, value) {
    const li = document.createElement('li');
    li.className = 'path-list-item';
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'path-list-input';
    input.value = value;
    input.spellcheck = false;
    const removeBtn = document.createElement('button');
    removeBtn.className = 'path-list-remove';
    removeBtn.textContent = '✕';
    removeBtn.title = 'Remove';
    removeBtn.addEventListener('click', () => li.remove());
    li.appendChild(input);
    li.appendChild(removeBtn);
    ul.appendChild(li);
  }

  _addListItem(listId) {
    const ul = this._c.querySelector(`#${listId}`);
    if (ul) this._appendListItem(ul, '');
    ul.lastElementChild?.querySelector('input')?.focus();
  }

  _collectList(listId) {
    return Array.from(
      this._c.querySelectorAll(`#${listId} .path-list-input`),
    ).map(el => el.value.trim()).filter(Boolean);
  }

  async _saveWhitelist() {
    const paths = this._collectList('whitelist-list');
    const resultEl = this._c.querySelector('#wl-result');
    try {
      await this._h.setWhitelist(this._s.vault, paths);
      resultEl.textContent = `Saved ${paths.length} path(s).`;
      this._sb.msg('Whitelist saved.');
    } catch (e) {
      resultEl.textContent = `Error: ${e}`;
    }
  }

  async _saveBlacklist() {
    const patterns = this._collectList('blacklist-list');
    const resultEl = this._c.querySelector('#bl-result');
    try {
      await this._h.setBlacklist(this._s.vault, patterns);
      resultEl.textContent = `Saved ${patterns.length} pattern(s).`;
      this._sb.msg('Blacklist saved.');
    } catch (e) {
      resultEl.textContent = `Error: ${e}`;
    }
  }

  // ── Vault lock ─────────────────────────────────────────────────────────────

  async _loadLockStatus() {
    try {
      const enabled = await this._h.vaultLockEnabled(this._s.vault);
      this._updateLockUi(enabled);
    } catch { /* silently proceed */ }
  }

  _updateLockUi(enabled) {
    const statusEl = this._c.querySelector('#vault-lock-status');
    const enableBtn = this._c.querySelector('#btn-lock-enable');
    const disableBtn = this._c.querySelector('#btn-lock-disable');
    const pwRow = this._c.querySelector('#vault-lock-pw-row');
    if (!statusEl) return;
    if (enabled) {
      statusEl.innerHTML = '<span style="color:#22c55e;">● Lock enabled</span>';
      if (pwRow) pwRow.style.display = 'none';
      if (enableBtn) enableBtn.style.display = 'none';
      if (disableBtn) disableBtn.style.display = '';
    } else {
      statusEl.innerHTML = '<span style="color:#ef4444;">○ Lock disabled</span>';
      if (pwRow) pwRow.style.display = '';
      if (enableBtn) enableBtn.style.display = '';
      if (disableBtn) disableBtn.style.display = 'none';
    }
  }

  async _enableLock() {
    const pw = this._c.querySelector('#vault-lock-pw')?.value.trim();
    const resultEl = this._c.querySelector('#lock-result');
    if (!pw) { resultEl.textContent = 'Enter a password first.'; return; }
    try {
      await this._h.vaultSetLock(this._s.vault, pw);
      this._c.querySelector('#vault-lock-pw').value = '';
      resultEl.textContent = 'Lock enabled.';
      this._sb.msg('Vault lock enabled.');
      this._updateLockUi(true);
    } catch (e) {
      resultEl.textContent = `Error: ${e}`;
    }
  }

  async _disableLock() {
    const resultEl = this._c.querySelector('#lock-result');
    try {
      await this._h.vaultClearLock(this._s.vault);
      resultEl.textContent = 'Lock removed.';
      this._sb.msg('Vault lock removed.');
      this._updateLockUi(false);
    } catch (e) {
      resultEl.textContent = `Error: ${e}`;
    }
  }
}

function esc(str) {
  return String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
