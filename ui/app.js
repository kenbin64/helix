/**
 * app.js — HELIX GUI entry point.
 *
 * Responsibilities:
 *   - State: vault path (localStorage), identity handle, current view.
 *   - IPC: thin wrappers around window.__TAURI__.core.invoke().
 *   - Router: mount/unmount view modules on navigation.
 *   - Panel: open/close the slide-in detail panel.
 *   - Status bar: vault, handle, ephemeral messages.
 */

import { SearchView } from './views/search.js';
import { InsightView } from './views/insight.js';
import { SocialsView } from './views/socials.js';
import { SyncView } from './views/sync.js';
import { SettingsView } from './views/settings.js';
import { ConnectionsView } from './views/connections.js';
import { mountUnlockScreen } from './views/unlock.js';

// ── IPC bridge ────────────────────────────────────────────────────────────────

async function invoke(cmd, args = {}) {
  return window.__TAURI__.core.invoke(cmd, args);
}

export const helix = {
  identity: (vault) => invoke('cmd_identity', { vault }),
  stats: (vault) => invoke('cmd_stats', { vault }),
  search: (vault, query, limit = 20) => invoke('cmd_search', { vault, query, limit }),
  hotSearch: (vault, prefix, limit = 40) => invoke('cmd_hot_search', { vault, prefix, limit }),
  manifestSince: (vault, sinceMs = 0) => invoke('cmd_manifest_since', { vault, sinceMs }),
  traverse: (vault, query, depth = 3, limit = 60) => invoke('cmd_traverse', { vault, query, depth, limit }),
  ingestPath: (vault, path) => invoke('cmd_ingest_path', { vault, path }),
  publishBluesky: (vault, handle, text) => invoke('cmd_publish_bluesky', { vault, handle, text }),
  publishMastodon: (vault, instance, handle, text) => invoke('cmd_publish_mastodon', { vault, instance, handle, text }),
  connectBluesky: (vault, handle, appPassword) => invoke('cmd_connect_bluesky', { vault, handle, appPassword }),
  connectMastodon: (vault, instance, handle, accessToken) => invoke('cmd_connect_mastodon', { vault, instance, handle, accessToken }),
  archiveBluesky: (vault, handle, remoteId, sourceUri, note, owned) =>
    invoke('cmd_archive_bluesky', { vault, handle, remoteId, sourceUri, note, owned }),
  archiveMastodon: (vault, instance, handle, remoteId, sourceUri, note, owned) =>
    invoke('cmd_archive_mastodon', { vault, instance, handle, remoteId, sourceUri, note, owned }),
  syncQr: (vault) => invoke('cmd_sync_qr', { vault }),
  bookmarkAdd: (vault, name, command) => invoke('cmd_bookmark_add', { vault, name, command }),
  bookmarkList: (vault, limit = 40) => invoke('cmd_bookmark_list', { vault, limit }),
  commandHistory: (vault, prefix = '', limit = 50) => invoke('cmd_command_history', { vault, prefix, limit }),
  // Connections Hub
  listConnections: (vault) => invoke('cmd_list_connections', { vault }),
  // Whitelist / blacklist
  getWhitelist: (vault) => invoke('cmd_get_whitelist', { vault }),
  setWhitelist: (vault, paths) => invoke('cmd_set_whitelist', { vault, paths }),
  getBlacklist: (vault) => invoke('cmd_get_blacklist', { vault }),
  setBlacklist: (vault, patterns) => invoke('cmd_set_blacklist', { vault, patterns }),
  // Vault UI lock
  vaultLockEnabled: (vault) => invoke('cmd_vault_lock_enabled', { vault }),
  vaultSetLock: (vault, password) => invoke('cmd_vault_set_lock', { vault, password }),
  vaultVerifyPassword: (vault, password) => invoke('cmd_vault_verify_password', { vault, password }),
  vaultClearLock: (vault) => invoke('cmd_vault_clear_lock', { vault }),
  // Oracle — MIND substrate (Layer 6)
  // x=vault entries, y=question, z=answer (z=x·y circuit)
  oracleAvailable: () => invoke('cmd_oracle_available', {}),
  nlSearch: (vault, query, limit = 20) => invoke('cmd_nl_search', { vault, query, limit }),
  oracleAsk: (vault, question, limit = 13) => invoke('cmd_oracle_ask', { vault, question, limit }),
  // Node metadata — editable in the 3D file-card HUD
  getNodeMeta: (vault, cid) => invoke('cmd_get_node_meta', { vault, cid }),
  setNodeMeta: (vault, cid, key, value) => invoke('cmd_set_node_meta', { vault, cid, key, value }),
};

// ── State ─────────────────────────────────────────────────────────────────────

const VAULT_KEY = 'helix.vault';
const DEFAULT_VAULT = '.helix';

export const state = {
  vault: localStorage.getItem(VAULT_KEY) || DEFAULT_VAULT,
  handle: '',
  view: 'search',

  setVault(v) {
    this.vault = v.trim() || DEFAULT_VAULT;
    localStorage.setItem(VAULT_KEY, this.vault);
    statusbar.updateVault(this.vault);
    this.refreshIdentity();
  },

  async refreshIdentity() {
    try {
      this.handle = await helix.identity(this.vault);
      statusbar.updateHandle(this.handle);
    } catch {
      this.handle = '';
      statusbar.updateHandle('');
    }
  },
};

// ── Status bar ────────────────────────────────────────────────────────────────

let _msgTimer = null;

export const statusbar = {
  updateVault(v) { document.getElementById('status-vault').textContent = v; },
  updateHandle(h) { document.getElementById('status-handle').textContent = h; },
  msg(text, ms = 3000) {
    const el = document.getElementById('status-msg');
    el.textContent = text;
    clearTimeout(_msgTimer);
    if (ms > 0) _msgTimer = setTimeout(() => { el.textContent = ''; }, ms);
  },
};

// ── Detail panel ──────────────────────────────────────────────────────────────

const panelEl = document.getElementById('panel');
const canvasEl = document.getElementById('canvas');

export const panel = {
  open(html) {
    panelEl.innerHTML = html;
    panelEl.setAttribute('aria-hidden', 'false');
    panelEl.classList.add('open');
    canvasEl.classList.add('panel-open');
  },
  close() {
    panelEl.classList.remove('open');
    canvasEl.classList.remove('panel-open');
    panelEl.setAttribute('aria-hidden', 'true');
    panelEl.innerHTML = '';
  },
};

// Close panel on Escape
document.addEventListener('keydown', e => { if (e.key === 'Escape') panel.close(); });

// ── Router ────────────────────────────────────────────────────────────────────

const VIEWS = {
  search: SearchView,
  insight: InsightView,
  socials: SocialsView,
  sync: SyncView,
  connections: ConnectionsView,
  settings: SettingsView,
};

let currentView = null;

function navigate(name) {
  if (currentView) {
    currentView.unmount();
    currentView = null;
  }
  panel.close();

  // Update nav buttons
  document.querySelectorAll('.nav-btn').forEach(btn => {
    btn.classList.toggle('active', btn.dataset.view === name);
  });

  state.view = name;
  canvasEl.innerHTML = '';
  currentView = new VIEWS[name](canvasEl, state, helix, statusbar, panel);
  currentView.mount();
}

// Sidebar click handler
document.getElementById('sidebar').addEventListener('click', e => {
  const btn = e.target.closest('.nav-btn');
  if (btn?.dataset.view) navigate(btn.dataset.view);
});

// ── Bootstrap ─────────────────────────────────────────────────────────────────

statusbar.updateVault(state.vault);

async function bootstrap() {
  let locked = false;
  try { locked = await helix.vaultLockEnabled(state.vault); } catch { /* vault may not exist yet */ }
  if (locked) {
    await mountUnlockScreen(helix, state, () => {
      state.refreshIdentity();
      navigate('search');
    });
  } else {
    state.refreshIdentity();
    navigate('search');
  }
}

bootstrap();
