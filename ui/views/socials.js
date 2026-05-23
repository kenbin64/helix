/**
 * views/socials.js — Social compose + archive.
 *
 * Left panel: compose textarea + platform selector + publish.
 * Right panel: URL archive (lens/owned) — paste a post URI, add a note.
 */

export class SocialsView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
    this._platform = 'bluesky'; // active platform
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-socials">
        <!-- Compose -->
        <div class="socials-compose">
          <h2>Compose</h2>
          <div class="platform-row" id="platform-row">
            <button class="platform-tag active" data-platform="bluesky">Bluesky</button>
            <button class="platform-tag"        data-platform="mastodon">Mastodon</button>
          </div>

          <!-- Bluesky fields -->
          <div id="bsky-fields">
            <div class="field-row">
              <label>Handle</label>
              <input id="bsky-handle" type="text" placeholder="you.bsky.social">
            </div>
          </div>

          <!-- Mastodon fields -->
          <div id="masto-fields" style="display:none">
            <div class="field-row">
              <label>Instance</label>
              <input id="masto-instance" type="text" placeholder="mastodon.social">
            </div>
            <div class="field-row">
              <label>Handle</label>
              <input id="masto-handle" type="text" placeholder="username">
            </div>
          </div>

          <div class="field-row">
            <label>Post text</label>
            <textarea id="post-text" maxlength="300" placeholder="What's happening?"></textarea>
          </div>
          <div class="char-count" id="char-count">0 / 300</div>
          <div class="btn-row">
            <button class="primary" id="btn-publish">Publish</button>
          </div>
          <div id="publish-result" style="font-size:11px; color: var(--accent); min-height:16px;"></div>
        </div>

        <!-- Archive -->
        <div class="socials-archive">
          <h2>Archive</h2>
          <p style="font-size:11px; color:var(--text-dim); line-height:1.6; margin-bottom:8px;">
            Paste the URL of a post to archive it as a lens pointer.<br>
            Check "Owned" if you authored it.
          </p>
          <div class="field-row">
            <label>Post URL</label>
            <input id="arc-url"  type="url"  placeholder="https://…">
          </div>
          <div class="field-row">
            <label>Remote ID (optional)</label>
            <input id="arc-id"   type="text" placeholder="post id or slug">
          </div>
          <div class="field-row">
            <label>Note</label>
            <input id="arc-note" type="text" placeholder="optional annotation">
          </div>
          <div class="btn-row">
            <label style="font-size:12px; display:flex; align-items:center; gap:6px; cursor:pointer;">
              <input type="checkbox" id="arc-owned"> Owned / authored
            </label>
            <button class="action" id="btn-archive">Archive</button>
          </div>
          <div id="archive-result" style="font-size:11px; color: var(--accent); min-height:16px;"></div>
        </div>
      </div>`;

    // Platform toggle
    this._c.querySelector('#platform-row').addEventListener('click', e => {
      const btn = e.target.closest('.platform-tag');
      if (!btn) return;
      this._platform = btn.dataset.platform;
      this._c.querySelectorAll('.platform-tag').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      this._c.querySelector('#bsky-fields').style.display = this._platform === 'bluesky' ? '' : 'none';
      this._c.querySelector('#masto-fields').style.display = this._platform === 'mastodon' ? '' : 'none';
    });

    // Char count
    const textArea = this._c.querySelector('#post-text');
    const charCount = this._c.querySelector('#char-count');
    textArea.addEventListener('input', () => {
      const n = textArea.value.length;
      charCount.textContent = `${n} / 300`;
      charCount.classList.toggle('warn', n > 270);
    });

    this._c.querySelector('#btn-publish').addEventListener('click', () => this._doPublish());
    this._c.querySelector('#btn-archive').addEventListener('click', () => this._doArchive());
  }

  unmount() { }

  async _doPublish() {
    const text = this._c.querySelector('#post-text').value.trim();
    if (!text) { this._sb.msg('Post text is empty.'); return; }

    const btn = this._c.querySelector('#btn-publish');
    const resultEl = this._c.querySelector('#publish-result');
    btn.disabled = true;
    resultEl.textContent = '';

    try {
      let permalink;
      if (this._platform === 'bluesky') {
        const handle = this._c.querySelector('#bsky-handle').value.trim();
        if (!handle) { this._sb.msg('Enter a Bluesky handle.'); return; }
        permalink = await this._h.publishBluesky(this._s.vault, handle, text);
      } else {
        const instance = this._c.querySelector('#masto-instance').value.trim();
        const handle = this._c.querySelector('#masto-handle').value.trim();
        if (!instance || !handle) { this._sb.msg('Enter Mastodon instance and handle.'); return; }
        permalink = await this._h.publishMastodon(this._s.vault, instance, handle, text);
      }
      resultEl.innerHTML = `Published: <a href="${esc(permalink)}" target="_blank">${esc(permalink)}</a>`;
      this._sb.msg('Published.');
      this._c.querySelector('#post-text').value = '';
      this._c.querySelector('#char-count').textContent = '0 / 300';
    } catch (err) {
      resultEl.textContent = `Error: ${err}`;
      this._sb.msg(`Publish failed: ${err}`);
    } finally {
      btn.disabled = false;
    }
  }

  async _doArchive() {
    const url = this._c.querySelector('#arc-url').value.trim();
    const remId = this._c.querySelector('#arc-id').value.trim() || url;
    const note = this._c.querySelector('#arc-note').value.trim();
    const owned = this._c.querySelector('#arc-owned').checked;

    if (!url) { this._sb.msg('Enter a post URL.'); return; }

    const btn = this._c.querySelector('#btn-archive');
    const resultEl = this._c.querySelector('#archive-result');
    btn.disabled = true;
    resultEl.textContent = '';

    try {
      let id;
      if (this._platform === 'bluesky') {
        const handle = this._c.querySelector('#bsky-handle').value.trim();
        id = await this._h.archiveBluesky(this._s.vault, handle || 'unknown', remId, url, note, owned);
      } else {
        const instance = this._c.querySelector('#masto-instance').value.trim() || 'mastodon.social';
        const handle = this._c.querySelector('#masto-handle').value.trim() || 'unknown';
        id = await this._h.archiveMastodon(this._s.vault, instance, handle, remId, url, note, owned);
      }
      resultEl.textContent = `Archived: ${id}`;
      this._sb.msg('Archived.');
      this._c.querySelector('#arc-url').value = '';
      this._c.querySelector('#arc-id').value = '';
      this._c.querySelector('#arc-note').value = '';
    } catch (err) {
      resultEl.textContent = `Error: ${err}`;
      this._sb.msg(`Archive failed: ${err}`);
    } finally {
      btn.disabled = false;
    }
  }
}

function esc(str) {
  return String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
