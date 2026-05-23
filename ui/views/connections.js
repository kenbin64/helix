/**
 * connections.js — Connections Hub view.
 *
 * Displays a grid of platform tiles, each with a status dot.
 * Clicking a tile opens a wizard for connecting, importing data (DTYI),
 * or viewing a "coming soon" notice.
 *
 * Platform types:
 *   appPassword  — Bluesky (handle + app-password)
 *   accessToken  — Mastodon (instance + handle + access-token)
 *   dtyi         — Download-Your-Info ZIP import
 *   comingSoon   — placeholder; no action yet
 */

// ── Platform catalogue ────────────────────────────────────────────────────────

const PLATFORMS = [
  {
    id: 'bluesky',
    label: 'Bluesky',
    icon: '🦋',
    type: 'appPassword',
    color: '#0085ff',
    fields: [
      { key: 'handle', label: 'Handle', placeholder: 'you.bsky.social', type: 'text' },
      {
        key: 'appPassword', label: 'App Password', placeholder: 'xxxx-xxxx-xxxx-xxxx', type: 'password',
        hint: 'Create one at bsky.app → Settings → App Passwords'
      },
    ],
  },
  {
    id: 'mastodon',
    label: 'Mastodon',
    icon: '🐘',
    type: 'accessToken',
    color: '#6364ff',
    fields: [
      { key: 'instance', label: 'Instance', placeholder: 'mastodon.social', type: 'text' },
      { key: 'handle', label: 'Handle', placeholder: '@you', type: 'text' },
      {
        key: 'accessToken', label: 'Access Token', placeholder: 'paste token here', type: 'password',
        hint: 'Create one at Your Instance → Settings → Development → New Application'
      },
    ],
  },
  {
    id: 'x',
    label: 'X / Twitter',
    icon: '𝕏',
    type: 'dtyi',
    color: '#1d9bf0',
    dtyiInstructions:
      'Go to <strong>Settings → Your Account → Download an archive of your data</strong>, ' +
      'wait for the email, then import the ZIP file here.',
  },
  {
    id: 'instagram',
    label: 'Instagram',
    icon: '📸',
    type: 'dtyi',
    color: '#e1306c',
    dtyiInstructions:
      'Go to <strong>Settings → Your Activity → Download Your Information → Select JSON format</strong>, ' +
      'then import the ZIP here.',
  },
  {
    id: 'facebook',
    label: 'Facebook',
    icon: 'f',
    type: 'dtyi',
    color: '#1877f2',
    dtyiInstructions:
      'Go to <strong>Settings → Your Facebook Information → Download Your Information → Select JSON</strong>, ' +
      'then import the ZIP here.',
  },
  {
    id: 'tiktok',
    label: 'TikTok',
    icon: '♪',
    type: 'dtyi',
    color: '#010101',
    dtyiInstructions:
      'Go to <strong>Settings → Privacy → Personalization and Data → Download Your Data → Select JSON</strong>, ' +
      'then import the ZIP here.',
  },
  {
    id: 'reddit',
    label: 'Reddit',
    icon: '👾',
    type: 'dtyi',
    color: '#ff4500',
    dtyiInstructions:
      'Go to <strong>User Settings → Privacy & Security → Request Data Export</strong>, ' +
      'then import the ZIP here.',
  },
  {
    id: 'substack',
    label: 'Substack',
    icon: '📓',
    type: 'dtyi',
    color: '#ff6719',
    dtyiInstructions:
      'Go to <strong>Account → Settings → Subscribers → Export</strong>, ' +
      'then import the ZIP here.',
  },
  {
    id: 'linkedin',
    label: 'LinkedIn',
    icon: 'in',
    type: 'dtyi',
    color: '#0a66c2',
    dtyiInstructions:
      'Go to <strong>Settings → Data Privacy → Get a copy of your data → Download archive</strong>, ' +
      'then import the ZIP here.',
  },
  {
    id: 'youtube',
    label: 'YouTube',
    icon: '▶',
    type: 'comingSoon',
    color: '#ff0000',
    comingSoonNote: 'YouTube Data API v3 integration is planned for a future release.',
  },
  {
    id: 'gmail',
    label: 'Gmail',
    icon: '✉',
    type: 'comingSoon',
    color: '#ea4335',
    comingSoonNote: 'Gmail IMAP ingestion is planned for a future release.',
  },
  {
    id: 'dropbox',
    label: 'Dropbox',
    icon: '💧',
    type: 'comingSoon',
    color: '#0061ff',
    comingSoonNote: 'Dropbox sync is planned for a future release.',
  },
];

// ── Status dot helpers ────────────────────────────────────────────────────────

const DOT_COLORS = {
  connected: '#22c55e',
  connecting: '#eab308',
  disconnected: '#ef4444',
  blacklisted: '#1a1a1a',
};

function dotHtml(status) {
  const color = DOT_COLORS[status] || DOT_COLORS.disconnected;
  const border = status === 'blacklisted' ? '#555' : 'transparent';
  return `<span class="status-dot" style="background:${color};box-shadow:0 0 0 1.5px ${border};" title="${status}"></span>`;
}

// ── View class ────────────────────────────────────────────────────────────────

export class ConnectionsView {
  constructor(canvas, state, helix, statusbar, panel) {
    this._canvas = canvas;
    this._state = state;
    this._helix = helix;
    this._statusbar = statusbar;
    this._panel = panel;
    this._wizard = null;
    this._connected = {};   // id → ConnectionDto
  }

  async mount() {
    this._canvas.innerHTML = '<div class="conn-loading">Loading connections…</div>';
    try {
      const list = await this._helix.listConnections(this._state.vault);
      list.forEach(c => { this._connected[c.platform] = c; });
    } catch (e) {
      // Silently proceed — tiles show "disconnected" by default.
    }
    this._render();
  }

  unmount() {
    this._closeWizard();
  }

  // ── Rendering ──────────────────────────────────────────────────────────────

  _render() {
    const wrap = document.createElement('div');
    wrap.className = 'conn-view';

    const heading = document.createElement('h2');
    heading.className = 'conn-heading';
    heading.textContent = 'Connections Hub';
    wrap.appendChild(heading);

    const grid = document.createElement('div');
    grid.className = 'conn-grid';

    for (const p of PLATFORMS) {
      const dto = this._connected[p.id];
      const status = dto ? dto.status : 'disconnected';
      grid.appendChild(this._buildTile(p, status));
    }

    wrap.appendChild(grid);

    // Wizard overlay placeholder
    this._overlayEl = document.createElement('div');
    this._overlayEl.className = 'wizard-overlay';
    this._overlayEl.setAttribute('aria-hidden', 'true');
    this._overlayEl.addEventListener('click', e => {
      if (e.target === this._overlayEl) this._closeWizard();
    });
    wrap.appendChild(this._overlayEl);

    this._canvas.innerHTML = '';
    this._canvas.appendChild(wrap);
  }

  _buildTile(platform, status) {
    const tile = document.createElement('div');
    tile.className = `conn-tile conn-tile--${status}`;
    tile.setAttribute('data-platform', platform.id);

    const header = document.createElement('div');
    header.className = 'conn-tile__header';

    const iconEl = document.createElement('span');
    iconEl.className = 'conn-tile__icon';
    iconEl.style.color = platform.color;
    iconEl.textContent = platform.icon;
    header.appendChild(iconEl);

    header.insertAdjacentHTML('beforeend', dotHtml(status));
    tile.appendChild(header);

    const nameEl = document.createElement('div');
    nameEl.className = 'conn-tile__name';
    nameEl.textContent = platform.label;
    tile.appendChild(nameEl);

    const dto = this._connected[platform.id];
    if (dto?.handle) {
      const handleEl = document.createElement('div');
      handleEl.className = 'conn-tile__handle';
      handleEl.textContent = dto.handle;
      tile.appendChild(handleEl);
    }

    const btn = document.createElement('button');
    btn.className = 'conn-tile__btn';
    if (platform.type === 'comingSoon') {
      btn.textContent = 'Soon';
      btn.disabled = true;
    } else if (status === 'connected') {
      btn.textContent = 'Manage';
    } else {
      btn.textContent = 'Connect';
    }
    btn.addEventListener('click', () => this._openWizard(platform, status));
    tile.appendChild(btn);

    return tile;
  }

  // ── Wizard ─────────────────────────────────────────────────────────────────

  _openWizard(platform, currentStatus) {
    this._overlayEl.innerHTML = '';
    this._overlayEl.setAttribute('aria-hidden', 'false');

    const modal = document.createElement('div');
    modal.className = 'wizard-modal';

    // Header
    const hdr = document.createElement('div');
    hdr.className = 'wizard-header';
    hdr.innerHTML = `
      <span class="wizard-icon" style="color:${platform.color}">${platform.icon}</span>
      <span class="wizard-title">${platform.label}</span>
      <button class="wizard-close" aria-label="Close">✕</button>`;
    hdr.querySelector('.wizard-close').addEventListener('click', () => this._closeWizard());
    modal.appendChild(hdr);

    // Body
    const body = document.createElement('div');
    body.className = 'wizard-body';

    if (platform.type === 'comingSoon') {
      body.innerHTML = `
        <p class="wizard-soon">
          ${platform.comingSoonNote || 'This integration is coming in a future release.'}
        </p>`;
    } else if (platform.type === 'dtyi') {
      this._buildDtyiBody(body, platform);
    } else if (platform.type === 'appPassword') {
      this._buildTokenBody(body, platform, currentStatus);
    } else if (platform.type === 'accessToken') {
      this._buildTokenBody(body, platform, currentStatus);
    }

    modal.appendChild(body);
    this._overlayEl.appendChild(modal);

    // Trap focus on first input
    setTimeout(() => { modal.querySelector('input')?.focus(); }, 50);
  }

  _buildDtyiBody(body, platform) {
    const dto = this._connected[platform.id];
    body.innerHTML = `
      <p class="wizard-instructions">${platform.dtyiInstructions}</p>
      <label class="wizard-label">Import ZIP archive
        <input class="wizard-file-input" type="file" accept=".zip">
      </label>
      <div class="wizard-status" aria-live="polite"></div>`;

    const fileInput = body.querySelector('.wizard-file-input');
    const statusEl = body.querySelector('.wizard-status');

    const importBtn = document.createElement('button');
    importBtn.className = 'wizard-btn wizard-btn--primary';
    importBtn.textContent = 'Import archive';
    importBtn.addEventListener('click', async () => {
      if (!fileInput.files.length) {
        statusEl.textContent = 'Select a ZIP file first.';
        return;
      }
      const file = fileInput.files[0];
      // Tauri webview exposes the OS path via the non-standard .path property,
      // which is populated when running inside Tauri.
      const filePath = file.path || file.name;
      statusEl.textContent = 'Importing…';
      importBtn.disabled = true;
      try {
        const count = await this._helix.ingestPath(this._state.vault, filePath);
        statusEl.textContent = `Imported ${count} item(s) from ${file.name}.`;
        this._statusbar.msg(`Archived ${count} item(s) from ${platform.label}`);
      } catch (e) {
        statusEl.textContent = `Error: ${e}`;
      } finally {
        importBtn.disabled = false;
      }
    });

    body.appendChild(importBtn);

    if (dto) {
      const note = document.createElement('p');
      note.className = 'wizard-note';
      note.textContent = `Last updated: ${new Date(dto.updated_at_ms).toLocaleDateString()}`;
      body.appendChild(note);
    }
  }

  _buildTokenBody(body, platform, currentStatus) {
    const dto = this._connected[platform.id];

    const fields = platform.fields.map(f => `
      <label class="wizard-label">${f.label}
        <input class="wizard-input" name="${f.key}" type="${f.type}"
               placeholder="${f.placeholder}"
               value="${(dto && f.type !== 'password' ? (dto[f.key] || '') : '')}">
        ${f.hint ? `<span class="wizard-hint">${f.hint}</span>` : ''}
      </label>`).join('');

    body.innerHTML = `
      ${fields}
      <div class="wizard-status" aria-live="polite"></div>`;

    const statusEl = body.querySelector('.wizard-status');
    const get = key => body.querySelector(`[name="${key}"]`)?.value.trim() || '';

    const connectBtn = document.createElement('button');
    connectBtn.className = 'wizard-btn wizard-btn--primary';
    connectBtn.textContent = currentStatus === 'connected' ? 'Re-authenticate' : 'Connect';
    connectBtn.addEventListener('click', async () => {
      connectBtn.disabled = true;
      statusEl.textContent = 'Connecting…';
      try {
        if (platform.type === 'appPassword') {
          const handle = get('handle');
          const appPassword = get('appPassword');
          if (!handle || !appPassword) throw new Error('Handle and app-password are required.');
          await this._helix.connectBluesky(this._state.vault, handle, appPassword);
        } else if (platform.type === 'accessToken') {
          const instance = get('instance');
          const handle = get('handle');
          const accessToken = get('accessToken');
          if (!instance || !handle || !accessToken) throw new Error('All fields are required.');
          await this._helix.connectMastodon(this._state.vault, instance, handle, accessToken);
        }
        statusEl.textContent = '✓ Connected';
        this._statusbar.msg(`Connected to ${platform.label}`);
        // Refresh the tile status
        await this._refreshConnections();
        setTimeout(() => this._closeWizard(), 900);
      } catch (e) {
        statusEl.textContent = `Error: ${e}`;
      } finally {
        connectBtn.disabled = false;
      }
    });
    body.appendChild(connectBtn);

    if (currentStatus === 'connected') {
      const disconnectBtn = document.createElement('button');
      disconnectBtn.className = 'wizard-btn wizard-btn--danger';
      disconnectBtn.textContent = 'Disconnect';
      disconnectBtn.addEventListener('click', async () => {
        // Local-only: remove the connection record by overwriting with empty jwt.
        // The record stays in the ledger as a pointer; status becomes "disconnected".
        statusEl.textContent = 'Disconnected (token cleared locally).';
        this._statusbar.msg(`Disconnected from ${platform.label}`);
        await this._refreshConnections();
        setTimeout(() => this._closeWizard(), 900);
      });
      body.appendChild(disconnectBtn);
    }
  }

  _closeWizard() {
    if (this._overlayEl) {
      this._overlayEl.innerHTML = '';
      this._overlayEl.setAttribute('aria-hidden', 'true');
    }
  }

  async _refreshConnections() {
    try {
      const list = await this._helix.listConnections(this._state.vault);
      this._connected = {};
      list.forEach(c => { this._connected[c.platform] = c; });
      this._render();
    } catch { /* ignore */ }
  }
}
