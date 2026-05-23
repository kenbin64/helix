/**
 * views/insight.js — Manifold insight view.
 *
 * Left: Canvas 2D bar chart — ingestion activity by day (manifest_since(0)).
 * Right: Namespace browser — hot_search("", 60) listing.
 *
 * Click a namespace → traverse graph drawn on the canvas.
 */

const DAY_MS = 86_400_000;

export class InsightView {
  constructor(container, state, helix, statusbar, panel) {
    this._c = container;
    this._s = state;
    this._h = helix;
    this._sb = statusbar;
    this._p = panel;
    this._mode = 'timeline'; // 'timeline' | 'graph'
  }

  mount() {
    this._c.innerHTML = `
      <div class="view-insight">
        <div class="insight-header">
          <button class="action active-tab" id="btn-timeline">Activity</button>
          <button class="action" id="btn-graph">Graph</button>
          <input id="graph-q" type="text" placeholder="Traverse query…"
                 style="flex:1; display:none" autocomplete="off">
          <button class="action" id="btn-refresh" title="Refresh">↺</button>
        </div>
        <div class="insight-body">
          <div class="insight-chart">
            <canvas id="chart"></canvas>
          </div>
          <div class="insight-ns">
            <h3>Namespaces</h3>
            <ul class="ns-list" id="ns-list"></ul>
          </div>
        </div>
      </div>`;

    this._canvas = this._c.querySelector('#chart');
    this._nsList = this._c.querySelector('#ns-list');
    this._graphQ = this._c.querySelector('#graph-q');

    this._c.querySelector('#btn-timeline').addEventListener('click', () => this._showTimeline());
    this._c.querySelector('#btn-graph').addEventListener('click', () => this._showGraphPanel());
    this._c.querySelector('#btn-refresh').addEventListener('click', () => this._load());

    this._resizeObs = new ResizeObserver(() => this._resizeCanvas());
    this._resizeObs.observe(this._canvas.parentElement);

    this._load();
  }

  unmount() {
    this._resizeObs?.disconnect();
  }

  async _load() {
    try {
      const [rows, ns] = await Promise.all([
        this._h.manifestSince(this._s.vault, 0),
        this._h.hotSearch(this._s.vault, '', 60),
      ]);
      this._rows = rows;
      this._ns = ns;
      this._renderNs();
      if (this._mode === 'timeline') this._drawTimeline(rows);
    } catch (err) {
      this._sb.msg(`Insight error: ${err}`);
    }
  }

  _showTimeline() {
    this._mode = 'timeline';
    this._graphQ.style.display = 'none';
    if (this._rows) this._drawTimeline(this._rows);
  }

  _showGraphPanel() {
    this._mode = 'graph';
    this._graphQ.style.display = '';
    this._graphQ.focus();
    this._graphQ.addEventListener('keydown', this._onGraphKey = e => {
      if (e.key === 'Enter') this._runTraverse();
    }, { once: false });
  }

  async _runTraverse() {
    const q = this._graphQ.value.trim();
    if (!q) return;
    try {
      const nodes = await this._h.traverse(this._s.vault, q, 3, 60);
      this._drawGraph(nodes);
      this._sb.msg(`${nodes.length} nodes`);
    } catch (err) {
      this._sb.msg(`Traverse error: ${err}`);
    }
  }

  _renderNs() {
    if (!this._ns?.length) return;
    this._nsList.innerHTML = this._ns.map(x => `<li data-x="${esc(x)}">${esc(x)}</li>`).join('');
    this._nsList.querySelectorAll('li').forEach(li => {
      li.addEventListener('click', () => {
        this._graphQ.value = li.dataset.x;
        this._showGraphPanel();
        this._runTraverse();
      });
    });
  }

  _resizeCanvas() {
    const parent = this._canvas.parentElement;
    const w = parent.clientWidth - 32;
    const h = Math.min(parent.clientHeight - 32, 320);
    this._canvas.width = w;
    this._canvas.height = h;
    if (this._mode === 'timeline' && this._rows) this._drawTimeline(this._rows);
    if (this._mode === 'graph' && this._nodes) this._drawGraph(this._nodes);
  }

  // ── Timeline bar chart ──────────────────────────────────────────────────────

  _drawTimeline(rows) {
    const ctx = this._canvas.getContext('2d');
    const W = this._canvas.width;
    const H = this._canvas.height;
    if (!W || !H) return;

    ctx.clearRect(0, 0, W, H);

    if (!rows.length) {
      ctx.fillStyle = '#666678';
      ctx.font = '13px system-ui';
      ctx.textAlign = 'center';
      ctx.fillText('No data yet.', W / 2, H / 2);
      return;
    }

    // Bucket by day
    const buckets = new Map();
    const nowDay = Math.floor(Date.now() / DAY_MS);
    const days = 30;
    for (let d = 0; d < days; d++) {
      buckets.set(nowDay - (days - 1 - d), 0);
    }
    for (const row of rows) {
      const d = Math.floor(row.timestamp_ms / DAY_MS);
      if (buckets.has(d)) buckets.set(d, buckets.get(d) + 1);
    }

    const vals = [...buckets.values()];
    const maxVal = Math.max(...vals, 1);

    const pad = { t: 12, b: 28, l: 8, r: 8 };
    const barW = (W - pad.l - pad.r) / days;
    const chartH = H - pad.t - pad.b;

    const ACCENT = '#c9a84c';
    const DIM = '#222230';

    [...buckets.entries()].forEach(([day, count], i) => {
      const x = pad.l + i * barW;
      const barH = count > 0 ? Math.max(2, (count / maxVal) * chartH) : 2;
      const y = pad.t + chartH - barH;

      ctx.fillStyle = count > 0 ? ACCENT : DIM;
      ctx.fillRect(x + 1, y, barW - 2, barH);

      // Day label every 7 days
      if (i % 7 === 0) {
        const date = new Date(day * DAY_MS);
        ctx.fillStyle = '#444458';
        ctx.font = '9px system-ui';
        ctx.textAlign = 'center';
        ctx.fillText(`${date.getMonth() + 1}/${date.getDate()}`, x + barW / 2, H - 4);
      }
    });

    // Y axis max label
    ctx.fillStyle = '#444458';
    ctx.font = '9px system-ui';
    ctx.textAlign = 'right';
    ctx.fillText(String(maxVal), pad.l - 2, pad.t + 8);
  }

  // ── Force-directed graph (Canvas 2D) ────────────────────────────────────────

  _drawGraph(nodes) {
    this._nodes = nodes;
    const ctx = this._canvas.getContext('2d');
    const W = this._canvas.width;
    const H = this._canvas.height;
    ctx.clearRect(0, 0, W, H);

    if (!nodes.length) {
      ctx.fillStyle = '#666678';
      ctx.font = '13px system-ui';
      ctx.textAlign = 'center';
      ctx.fillText('No traversal results.', W / 2, H / 2);
      return;
    }

    // Assign positions by hop ring
    const maxHop = Math.max(...nodes.map(n => n.hop), 1);
    const positioned = nodes.map((n, i) => {
      const ring = n.hop / maxHop;
      const angle = (i / nodes.length) * Math.PI * 2;
      const r = ring * Math.min(W, H) * 0.38;
      return {
        ...n,
        px: W / 2 + Math.cos(angle) * r,
        py: H / 2 + Math.sin(angle) * r,
      };
    });

    // Draw edges
    ctx.strokeStyle = '#222230';
    ctx.lineWidth = 1;
    for (let i = 1; i < positioned.length; i++) {
      const prev = positioned[i - 1];
      const cur = positioned[i];
      if (cur.hop === prev.hop + 1) {
        ctx.beginPath();
        ctx.moveTo(prev.px, prev.py);
        ctx.lineTo(cur.px, cur.py);
        ctx.stroke();
      }
    }

    // Draw nodes
    for (const n of positioned) {
      const isRoot = n.hop === 0;
      ctx.beginPath();
      ctx.arc(n.px, n.py, isRoot ? 6 : 4, 0, Math.PI * 2);
      ctx.fillStyle = isRoot ? '#c9a84c' : `hsl(${220 + n.hop * 20}, 40%, 60%)`;
      ctx.fill();

      // Label (truncated)
      const label = n.y_invoked.length > 20 ? n.y_invoked.slice(0, 18) + '…' : n.y_invoked;
      ctx.fillStyle = '#d4d0c8';
      ctx.font = '9px system-ui';
      ctx.textAlign = 'center';
      ctx.fillText(label, n.px, n.py - 8);
    }
  }
}

function esc(str) {
  return String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}
