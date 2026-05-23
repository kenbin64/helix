/**
 * unlock.js — Vault UI lock screen.
 *
 * Shown on startup when vault_lock_enabled is true.
 * Renders a full-viewport overlay with a password prompt.
 * Calls cmd_vault_verify_password; on success invokes onUnlock().
 *
 * Usage:
 *   import { mountUnlockScreen } from './views/unlock.js';
 *   await mountUnlockScreen(helix, state, onUnlock);
 */

export function mountUnlockScreen(helix, state, onUnlock) {
  return new Promise(resolve => {
    const overlay = document.createElement('div');
    overlay.id = 'vault-lock-overlay';
    overlay.setAttribute('role', 'dialog');
    overlay.setAttribute('aria-modal', 'true');
    overlay.setAttribute('aria-label', 'Vault locked');
    overlay.innerHTML = `
      <div class="unlock-box">
        <div class="unlock-logo">
          <span class="unlock-icon">🔒</span>
          <span class="unlock-brand">HELIX</span>
        </div>
        <p class="unlock-prompt">Vault is locked. Enter your master password to continue.</p>
        <input id="unlock-pw" class="unlock-input" type="password"
               placeholder="Master password" autocomplete="current-password" autofocus>
        <button id="unlock-btn" class="unlock-btn">Unlock</button>
        <p id="unlock-error" class="unlock-error" aria-live="assertive"></p>
      </div>`;

    document.body.appendChild(overlay);

    const pwInput = overlay.querySelector('#unlock-pw');
    const btn = overlay.querySelector('#unlock-btn');
    const errorEl = overlay.querySelector('#unlock-error');

    async function attempt() {
      errorEl.textContent = '';
      btn.disabled = true;
      btn.textContent = 'Checking…';
      try {
        const ok = await helix.vaultVerifyPassword(state.vault, pwInput.value);
        if (ok) {
          overlay.classList.add('unlock-fade-out');
          setTimeout(() => {
            overlay.remove();
            onUnlock();
            resolve();
          }, 280);
        } else {
          errorEl.textContent = 'Incorrect password.';
          pwInput.value = '';
          pwInput.focus();
        }
      } catch (e) {
        errorEl.textContent = `Error: ${e}`;
      } finally {
        btn.disabled = false;
        btn.textContent = 'Unlock';
      }
    }

    btn.addEventListener('click', attempt);
    pwInput.addEventListener('keydown', e => { if (e.key === 'Enter') attempt(); });
    pwInput.focus();
  });
}
