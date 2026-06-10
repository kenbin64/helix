/**
 * manifold.js — HELIX ManifoldSurface (Layer 5–6: LIFE + MIND)
 *
 * WebGL2 3D cognitive manifold. Every vault entry is a point whose 3D home
 * coordinates are derived from its source URI path segments — not a hierarchy,
 * but dimensional coordinates. car.engine.piston and boat.engine.piston cluster
 * near each other because they share the "engine" and "piston" dimensions.
 *
 * The user (y) moves through the field. Nodes reorganise along z = x·y.
 * Selecting a node performs a dimensional crossing: z → x (the next dimension).
 * The camera traverses the 1-0-1 bridge — never snaps, never teleports.
 *
 * Diamond Substrate frame contract: SAMPLE → EVALUATE → PUBLISH → RENDER
 * Single domain owner. Nothing else touches these canvases.
 *
 * Visual palette: void #070b14, dim #1a2a4a, active #4a9eff, oracle #7fffcf
 */

// ── Inline vec3 (zero external deps) ─────────────────────────────────────────
const v3 = {
  mk: (x = 0, y = 0, z = 0) => [x, y, z],
  add: (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]],
  sub: (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
  scl: (a, s) => [a[0] * s, a[1] * s, a[2] * s],
  dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
  len: a => Math.sqrt(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]),
  nrm: a => { const l = Math.sqrt(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]); return l > 1e-9 ? [a[0] / l, a[1] / l, a[2] / l] : [0, 0, 0]; },
  lerp: (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t],
  dist: (a, b) => { const dx = a[0] - b[0], dy = a[1] - b[1], dz = a[2] - b[2]; return Math.sqrt(dx * dx + dy * dy + dz * dz); },
  cp: a => [a[0], a[1], a[2]],
};

// ── Inline mat4 (column-major, WebGL convention) ──────────────────────────────
function m4persp(fovRad, aspect, near, far) {
  const f = 1 / Math.tan(fovRad * 0.5), nf = 1 / (near - far);
  const m = new Float32Array(16);
  m[0] = f / aspect; m[5] = f; m[10] = (far + near) * nf; m[11] = -1; m[14] = 2 * far * near * nf;
  return m;
}

function m4lookAt(eye, ctr, up) {
  const m = new Float32Array(16);
  let zx = eye[0] - ctr[0], zy = eye[1] - ctr[1], zz = eye[2] - ctr[2];
  let l = Math.sqrt(zx * zx + zy * zy + zz * zz); if (l > 0) { zx /= l; zy /= l; zz /= l; }
  let xx = up[1] * zz - up[2] * zy, xy = up[2] * zx - up[0] * zz, xz = up[0] * zy - up[1] * zx;
  l = Math.sqrt(xx * xx + xy * xy + xz * xz); if (l > 0) { xx /= l; xy /= l; xz /= l; }
  const yx = zy * xz - zz * xy, yy = zz * xx - zx * xz, yz = zx * xy - zy * xx;
  m[0] = xx; m[1] = yx; m[2] = zx; m[3] = 0;
  m[4] = xy; m[5] = yy; m[6] = zy; m[7] = 0;
  m[8] = xz; m[9] = yz; m[10] = zz; m[11] = 0;
  m[12] = -(xx * eye[0] + xy * eye[1] + xz * eye[2]);
  m[13] = -(yx * eye[0] + yy * eye[1] + yz * eye[2]);
  m[14] = -(zx * eye[0] + zy * eye[1] + zz * eye[2]);
  m[15] = 1;
  return m;
}

function m4mul(a, b) {
  const m = new Float32Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++)
    m[c * 4 + r] = a[0 * 4 + r] * b[c * 4 + 0] + a[1 * 4 + r] * b[c * 4 + 1] + a[2 * 4 + r] * b[c * 4 + 2] + a[3 * 4 + r] * b[c * 4 + 3];
  return m;
}

// ── GLSL shaders ──────────────────────────────────────────────────────────────
const NODE_V = `#version 300 es
in vec3 a_pos; in float a_sz; in vec4 a_col; in float a_type;
uniform mat4 u_vp;
out vec4 v_col;
out float v_type;
void main(){
  vec4 cp=u_vp*vec4(a_pos,1.0);
  gl_Position=cp;
  gl_PointSize=clamp(a_sz*380.0/cp.w,2.0,48.0);
  v_col=a_col;
  v_type=a_type;
}`;

// CARD_F: unified fragment shader — circle (oracle), file card (rounded rect), folder (diamond)
const CARD_F = `#version 300 es
precision mediump float;
in vec4 v_col;
in float v_type;   // 0=circle  1=file-card  2=folder
out vec4 o;
void main(){
  vec2 uv = gl_PointCoord * 2.0 - 1.0;

  if (v_type > 1.5) {
    // Folder: diamond / rhombus
    float d = abs(uv.x) + abs(uv.y);
    if (d > 1.10) discard;
    float edge = 1.0 - smoothstep(0.86, 1.08, d);
    float inner = smoothstep(0.60, 0.86, d);
    o = vec4(mix(v_col.rgb * 1.5, v_col.rgb * 0.25, inner) * edge, v_col.a * edge);
    return;
  }

  if (v_type > 0.5) {
    // File card: rounded rectangle SDF
    vec2 b = vec2(0.70, 0.50);
    float r = 0.10;
    vec2 q = abs(uv) - b;
    float sd = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    if (sd > 0.0) discard;
    float rim  = 1.0 - smoothstep(-0.08, 0.0, sd);
    float body = 1.0;
    vec3 bodyCol = v_col.rgb * 0.16;
    vec3 rimCol  = v_col.rgb * 1.40;
    o = vec4(mix(bodyCol, rimCol, rim), v_col.a * body);
    return;
  }

  // Circle — oracle / social nodes
  float r2 = dot(uv, uv);
  if (r2 > 1.0) discard;
  float e = 1.0 - smoothstep(0.35, 1.0, sqrt(r2));
  o = vec4(v_col.rgb, v_col.a * e);
}`;

const EDGE_V = `#version 300 es
in vec3 a_pos; in float a_a;
uniform mat4 u_vp;
out float v_a;
void main(){ gl_Position=u_vp*vec4(a_pos,1.0); v_a=a_a; }`;

const EDGE_F = `#version 300 es
precision mediump float;
in float v_a; out vec4 o;
void main(){ o=vec4(0.118,0.227,0.369, v_a*0.30); }`;

// ── Helpers ───────────────────────────────────────────────────────────────────
function djb2(s) {
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = Math.imul(h, 33) ^ s.charCodeAt(i);
  return h >>> 0;
}

const _coordCache = new Map();
function segCoord(seg, axis) {
  const k = axis + ':' + seg;
  if (_coordCache.has(k)) return _coordCache.get(k);
  const h = djb2(seg);
  // Spread across [-55,55]; different bit ranges per axis for decorrelation
  const v = (((h >> (axis * 7)) & 0x7ff) / 0x7ff) * 110 - 55;
  _coordCache.set(k, v); return v;
}

function parseSegs(source) {
  // "social://bluesky/ken" → ["social","bluesky","ken"]
  // "file:///C:/Users/Documents/projects/helix/note.txt" → ["documents","projects","helix","note"]
  const s = source
    .replace(/^[a-z][a-z0-9+\-.]*:\/\//, '')
    .replace(/^\/+/, '');
  return s.split(/[\/\\?#]/)
    .map(p => p.replace(/\.[^.]*$/, '').toLowerCase().trim())
    .filter(Boolean)
    .slice(0, 4);
}

// Home coordinates from three consecutive path segments starting at dimension `d`.
// As you cross deeper (d grows), a segment that was a back axis becomes the front
// axis: this is the literal z -> x dimensional crossing.
function homeAtDepth(segs, cid, d) {
  const s0 = segs[d], s1 = segs[d + 1], s2 = segs[d + 2];
  const cx = s0 ? segCoord(s0, 0) : 0;
  const cy = s1 ? segCoord(s1, 1) : 0;
  const cz = s2 ? segCoord(s2, 2) : 0;
  // Per-node jitter so same-source nodes don't stack exactly
  const j = djb2(cid || segs.join('/'));
  return [
    cx + ((j & 0x3f) - 32) * 0.75,
    cy + (((j >> 6) & 0x3f) - 32) * 0.75,
    cz + (((j >> 12) & 0x1f) - 16) * 0.55,
  ];
}

function sourceHome(source, cid) {
  return homeAtDepth(parseSegs(source), cid, 0);
}

// Namespace → RGB (0–1 range)
const NS_COL = {
  social: [0.29, 0.62, 1.00],
  bluesky: [0.29, 0.62, 1.00],
  mastodon: [0.38, 0.35, 0.87],
  file: [0.54, 0.87, 0.50],
  note: [0.94, 0.82, 0.50],
  mail: [0.88, 0.44, 0.38],
  gmail: [0.88, 0.44, 0.38],
  bookmark: [0.80, 0.60, 0.30],
  reddit: [1.00, 0.40, 0.20],
  twitter: [0.30, 0.70, 1.00],
  instagram: [0.80, 0.40, 0.80],
};
function nsColor(source) {
  for (const seg of parseSegs(source)) {
    const c = NS_COL[seg]; if (c) return c;
  }
  return [0.40, 0.60, 0.80];
}

// ── ManifoldSurface ───────────────────────────────────────────────────────────
export class ManifoldSurface {
  constructor(glCanvas, labelCanvas) {
    this._glc = glCanvas;
    this._lbc = labelCanvas;
    this._gl = null;
    this._lbctx = null;
    this._vpLast = null;  // cached each frame for getVP() / getScreenPos()

    // Node pool: {id, pos, vel, home, label, source, segs, relevance, type, col, opacity, answer?}
    this._nodes = [];
    // Edge data rebuilt on each node ingest
    this._edgeActive = [];
    this._edgePairs = [];   // flat pairs [i,j, i,j, ...]
    this._edgeCount = 0;

    // Camera — spherical coords + smooth lerp (1-0-1: smooth traversal is the bridge)
    this._cam = {
      focal: v3.mk(), focalT: v3.mk(),
      theta: 0.4, thetaT: 0.4,
      phi: 0.18, phiT: 0.18,
      r: 80, rT: 80,
    };

    // Interaction
    this._mx = 0; this._my = 0;
    this._drag = false; this._dragTheta = 0; this._dragPhi = 0;
    this._dragX = 0; this._dragY = 0; this._dragMoved = false;
    this._hov = -1; this._sel = -1;
    this._dim = 0;          // current dimensional depth — which segment maps to the x axis
    this._crossPath = [];   // segments crossed into; the breadcrumb of z -> x descents
    this._onNodeSelectCb = null;

    // Pending updates (SAMPLE queue)
    this._pendNodes = null;
    this._pendOracle = null;
    this._onFolderExplodeCb = null;
    this._lensTerms = [];

    this._t = 0;
    this._disposed = false;
    this._rafId = null;
    this._prog = { node: null, edge: null };
    this._buf = { nodeVAO: null, nodeVBO: null, edgeVAO: null, edgeVBO: null };
    this._w = 1; this._h = 1;

    this._init();
  }

  // ── Public API ──────────────────────────────────────────────────────────────

  /** Register callback invoked when user selects a node. cb(node) */
  onNodeSelect(cb) { this._onNodeSelectCb = cb; }

  /** Register callback invoked when a folder node is exploded. cb(matchingNodes) */
  onFolderExplode(cb) { this._onFolderExplodeCb = cb; }

  /** Returns the current view-projection matrix (for external HUD projection). */
  getVP() { return this._vpLast; }

  /** Project a world-space position to [screenX, screenY], or null if behind camera. */
  getScreenPos(worldPos) {
    if (!this._vpLast) return null;
    return this._project(worldPos, this._vpLast);
  }

  /** Schedule a node update from vault search results. */
  setNodes(hits) { this._pendNodes = hits; }

  /** Schedule an oracle answer to materialise as a MIND node. */
  setOracleAnswer(ans) { this._pendOracle = ans; }

  /** Update the active lens query terms (for visual highlighting). */
  setLensText(text) {
    this._lensTerms = text.toLowerCase().split(/\s+/).filter(Boolean);
  }

  dispose() {
    this._disposed = true;
    if (this._rafId) cancelAnimationFrame(this._rafId);
    this._resizeObs?.disconnect();
    const gl = this._gl; if (!gl) return;
    gl.deleteProgram(this._prog.node);
    gl.deleteProgram(this._prog.edge);
    gl.deleteBuffer(this._buf.nodeVBO);
    gl.deleteBuffer(this._buf.edgeVBO);
    if (this._buf.nodeVAO) gl.deleteVertexArray(this._buf.nodeVAO);
    if (this._buf.edgeVAO) gl.deleteVertexArray(this._buf.edgeVAO);
    // Remove global mouseup listener
    window.removeEventListener('mouseup', this._boundUp);
  }

  // ── Initialisation ──────────────────────────────────────────────────────────

  _init() {
    // Try progressively relaxed options — some WebView2 / GPU driver combos
    // reject alpha:false or antialias but will honour a bare context request.
    let gl = this._glc.getContext('webgl2', { antialias: true, alpha: false, depth: false, failIfMajorPerformanceCaveat: false });
    if (!gl) gl = this._glc.getContext('webgl2', { failIfMajorPerformanceCaveat: false });
    if (!gl) gl = this._glc.getContext('webgl2');
    if (!gl) {
      // Diagnose: test a fresh canvas so we don't collide with this one
      const probe = document.createElement('canvas');
      const hasGL1 = !!probe.getContext('webgl');
      const hasGL2 = !!probe.getContext('webgl2');
      console.error('[helix manifold] WebGL2 unavailable. webgl:', hasGL1, 'webgl2:', hasGL2,
        'renderer:', (probe.getContext('webgl')?.getParameter(probe.getContext('webgl')?.RENDERER) ?? 'n/a'));
      document.title = `HELIX [WebGL2:${hasGL2 ? 'ok' : 'NO'} WebGL1:${hasGL1 ? 'ok' : 'NO'}]`;
      this._showFallback();
      return;
    }
    this._gl = gl;
    this._lbctx = this._lbc.getContext('2d');

    this._prog.node = this._mkProg(NODE_V, CARD_F);
    this._prog.edge = this._mkProg(EDGE_V, EDGE_F);
    if (!this._prog.node || !this._prog.edge) return;

    this._initBufs();

    gl.clearColor(0.027, 0.043, 0.078, 1);  // #070b14 — the void
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);

    this._resizeObs = new ResizeObserver(() => this._resize());
    this._resizeObs.observe(this._glc.parentElement || this._glc);
    this._resize();

    this._glc.addEventListener('mousemove', e => this._onMove(e));
    this._glc.addEventListener('mousedown', e => this._onDown(e));
    this._glc.addEventListener('click', e => this._onClick(e));
    this._glc.addEventListener('wheel', e => this._onWheel(e), { passive: true });
    // mouseup on window so drag releases even when cursor leaves canvas
    this._boundUp = e => this._onUp(e);
    window.addEventListener('mouseup', this._boundUp);
    // Right-click ascends a dimension (cross out) — the crossing is reversible
    this._glc.addEventListener('contextmenu', e => { e.preventDefault(); this._crossOut(); });

    this._rafId = requestAnimationFrame(ts => this._frame(ts));
  }

  _resize() {
    const p = this._glc.parentElement || this._glc;
    const w = p.clientWidth || this._glc.clientWidth || 800;
    const h = p.clientHeight || this._glc.clientHeight || 600;
    this._glc.width = w; this._glc.height = h;
    this._lbc.width = w; this._lbc.height = h;
    this._w = w; this._h = h;
    if (this._gl) this._gl.viewport(0, 0, w, h);
  }

  _mkProg(vs, fs) {
    const gl = this._gl;
    const cv = gl.createShader(gl.VERTEX_SHADER);
    gl.shaderSource(cv, vs); gl.compileShader(cv);
    if (!gl.getShaderParameter(cv, gl.COMPILE_STATUS)) {
      console.error('ManifoldSurface VS:', gl.getShaderInfoLog(cv)); return null;
    }
    const cf = gl.createShader(gl.FRAGMENT_SHADER);
    gl.shaderSource(cf, fs); gl.compileShader(cf);
    if (!gl.getShaderParameter(cf, gl.COMPILE_STATUS)) {
      console.error('ManifoldSurface FS:', gl.getShaderInfoLog(cf)); return null;
    }
    const prog = gl.createProgram();
    gl.attachShader(prog, cv); gl.attachShader(prog, cf);
    gl.linkProgram(prog);
    gl.deleteShader(cv); gl.deleteShader(cf);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      console.error('ManifoldSurface Link:', gl.getProgramInfoLog(prog)); return null;
    }
    return prog;
  }

  _initBufs() {
    const gl = this._gl;
    const NSTRIDE = 9 * 4;  // pos[3] sz[1] col[4] type[1] = 9 floats × 4 bytes

    this._buf.nodeVBO = gl.createBuffer();
    this._buf.nodeVAO = gl.createVertexArray();
    gl.bindVertexArray(this._buf.nodeVAO);
    gl.bindBuffer(gl.ARRAY_BUFFER, this._buf.nodeVBO);
    const np = this._prog.node;
    const ap = gl.getAttribLocation(np, 'a_pos');
    const as = gl.getAttribLocation(np, 'a_sz');
    const ac = gl.getAttribLocation(np, 'a_col');
    const at = gl.getAttribLocation(np, 'a_type');
    gl.enableVertexAttribArray(ap); gl.vertexAttribPointer(ap, 3, gl.FLOAT, false, NSTRIDE, 0);
    gl.enableVertexAttribArray(as); gl.vertexAttribPointer(as, 1, gl.FLOAT, false, NSTRIDE, 12);
    gl.enableVertexAttribArray(ac); gl.vertexAttribPointer(ac, 4, gl.FLOAT, false, NSTRIDE, 16);
    if (at >= 0) { gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, 1, gl.FLOAT, false, NSTRIDE, 32); }
    gl.bindVertexArray(null);

    const ESTRIDE = 4 * 4;  // pos[3] a[1] = 4 floats
    this._buf.edgeVBO = gl.createBuffer();
    this._buf.edgeVAO = gl.createVertexArray();
    gl.bindVertexArray(this._buf.edgeVAO);
    gl.bindBuffer(gl.ARRAY_BUFFER, this._buf.edgeVBO);
    const ep = this._prog.edge;
    const eap = gl.getAttribLocation(ep, 'a_pos');
    const eaa = gl.getAttribLocation(ep, 'a_a');
    gl.enableVertexAttribArray(eap); gl.vertexAttribPointer(eap, 3, gl.FLOAT, false, ESTRIDE, 0);
    gl.enableVertexAttribArray(eaa); gl.vertexAttribPointer(eaa, 1, gl.FLOAT, false, ESTRIDE, 12);
    gl.bindVertexArray(null);
  }

  // ── Frame loop (Diamond Substrate) ─────────────────────────────────────────

  _frame(ts) {
    if (this._disposed) return;
    this._t = ts * 0.001;
    this._sample();
    this._evaluate();
    this._publish();
    this._render();
    this._rafId = requestAnimationFrame(t2 => this._frame(t2));
  }

  // SAMPLE — process pending updates from IPC
  _sample() {
    if (this._pendNodes !== null) {
      this._ingestNodes(this._pendNodes);
      this._pendNodes = null;
    }
    if (this._pendOracle !== null) {
      this._ingestOracle(this._pendOracle);
      this._pendOracle = null;
    }
  }

  // EVALUATE — physics + camera
  _evaluate() {
    this._stepForces();
    this._lerpCamera();
    this._updateOpacities();
  }

  // PUBLISH — write node data to GPU buffers
  _publish() {
    this._uploadNodes();
    this._uploadEdges();
  }

  // RENDER — GPU draw calls + 2D label overlay
  _render() {
    const gl = this._gl; if (!gl) return;
    gl.clear(gl.COLOR_BUFFER_BIT);
    this._vpLast = this._vp();
    this._drawEdges(this._vpLast);
    this._drawNodes(this._vpLast);
    this._drawLabels(this._vpLast);
  }

  // ── Node ingestion ──────────────────────────────────────────────────────────

  _ingestNodes(hits) {
    if (!hits || !hits.length) {
      for (const n of this._nodes) n.relevance = 0;
      return;
    }

    const maxM = Math.max(1, ...hits.map(h => h.matches || 1));
    const existing = new Map(this._nodes.map(n => [n.id, n]));
    const seen = new Set();

    for (const h of hits) {
      const rel = (h.matches || 1) / maxM;
      if (existing.has(h.cid)) {
        const n = existing.get(h.cid);
        n.relevance = rel;
        n.label = h.snippet.slice(0, 60).replace(/\n/g, ' ');
        seen.add(h.cid);
      } else {
        const home = sourceHome(h.source, h.cid);
        const typeId = h.source?.startsWith('file://') ? 1.0 : 0.0;
        this._nodes.push({
          id: h.cid,
          pos: v3.cp(home),
          vel: v3.mk(),
          home,
          label: h.snippet.slice(0, 60).replace(/\n/g, ' '),
          source: h.source,
          segs: parseSegs(h.source),
          relevance: rel,
          type: typeId === 1.0 ? 'file' : 'vault',
          typeId,
          col: nsColor(h.source),
          opacity: 0,
        });
        seen.add(h.cid);
      }
    }

    // Fade nodes not in current result set (keep them, just dim — they exist in the field)
    for (const n of this._nodes) {
      if (n.type === 'vault' && !seen.has(n.id)) n.relevance = 0;
    }

    this._rebuildEdges();
    this._deriveFolderNodes();

    // Fly camera to centroid of top-relevance nodes — the lens repositions
    const top = this._nodes.filter(n => n.relevance > 0.4);
    if (top.length > 0) {
      const cx = top.reduce((s, n) => s + n.home[0], 0) / top.length;
      const cy = top.reduce((s, n) => s + n.home[1], 0) / top.length;
      const cz = top.reduce((s, n) => s + n.home[2], 0) / top.length;
      this._cam.focalT = [cx, cy, cz];
      this._cam.rT = Math.max(40, Math.min(90, 45 + Math.sqrt(top.length) * 5));
    }
  }

  // Derive implicit folder nodes from loaded file nodes (1 folder per unique parent path).
  _deriveFolderNodes() {
    const folderMap = new Map();
    for (const n of this._nodes) {
      if (n.typeId !== 1.0) continue;
      const segs = parseSegs(n.source);
      if (segs.length < 2) continue;
      const key = segs.slice(0, -1).join('/');
      if (!folderMap.has(key)) folderMap.set(key, { children: [], segs: segs.slice(0, -1) });
      folderMap.get(key).children.push(n);
    }
    const existing = new Set(this._nodes.filter(n => n.type === 'folder').map(n => n.id));
    for (const [key, { children, segs }] of folderMap) {
      const fid = 'folder:' + key;
      if (existing.has(fid)) continue;
      const cx = children.reduce((s, n) => s + n.home[0], 0) / children.length;
      const cy = children.reduce((s, n) => s + n.home[1], 0) / children.length + 9;
      const cz = children.reduce((s, n) => s + n.home[2], 0) / children.length;
      const home = [cx, cy, cz];
      this._nodes.push({
        id: fid,
        pos: v3.cp(home),
        vel: v3.mk(),
        home,
        label: '\uD83D\uDCC1 ' + (segs[segs.length - 1] || key),
        source: 'folder://' + key,
        segs,
        folderKey: key,
        childCount: children.length,
        relevance: 0.55,
        type: 'folder',
        typeId: 2.0,
        col: [0.94, 0.82, 0.50],  // amber
        opacity: 0,
      });
    }
  }

  // Explode a folder: dim non-members, brighten members, fly camera.
  _explodeFolder(folderKey) {
    const match = n => {
      if (n.type === 'folder') return n.folderKey?.startsWith(folderKey);
      return parseSegs(n.source).slice(0, -1).join('/').startsWith(folderKey);
    };
    const inSet = this._nodes.filter(match);
    for (const n of this._nodes) n.relevance = match(n) ? 1.0 : 0.05;
    if (inSet.length > 0) {
      const cx = inSet.reduce((s, n) => s + n.home[0], 0) / inSet.length;
      const cy = inSet.reduce((s, n) => s + n.home[1], 0) / inSet.length;
      const cz = inSet.reduce((s, n) => s + n.home[2], 0) / inSet.length;
      this._cam.focalT = [cx, cy, cz];
      this._cam.rT = Math.max(18, Math.min(65, 14 + inSet.length * 1.4));
    }
    if (this._onFolderExplodeCb) this._onFolderExplodeCb(inSet);
  }

  // ── Dimensional crossing (z -> x) ───────────────────────────────────────────
  // The header contract: selecting a node crosses a dimension. The segment it lives
  // in becomes the container, the NEXT segment becomes the new primary axis, the
  // field reorganises, and the camera traverses smoothly (the 1-0-1 bridge: lerp,
  // never snap). Reversible: _crossOut ascends back up.

  _flyTo(pos) {
    this._cam.focalT = v3.cp(pos);
    this._cam.rT = Math.max(20, this._cam.rT * 0.55);
    this._cam.thetaT += 0.08;  // slight orbit for depth cue
  }

  _crossInto(n) {
    // Oracle and folder nodes carry no path sub-dimension to cross into.
    if (n.type === 'oracle' || n.type === 'folder') { this._flyTo(n.pos); return; }
    const d = this._dim;
    // Need a current segment to enter, and a next one to spread the new field by.
    if (n.segs[d] === undefined || n.segs[d + 1] === undefined) { this._flyTo(n.pos); return; }
    this._crossPath.push(n.segs[d]);
    this._dim = d + 1;
    this._reproject();
  }

  _crossOut() {
    if (!this._crossPath.length) return;
    this._crossPath.pop();
    this._dim = Math.max(0, this._dim - 1);
    this._reproject();
  }

  // Recompute homes at the current depth: nodes inside the crossed container come
  // into the field (their back segment is now the front axis); the rest fade out.
  // Camera flies to the new container centroid; the force sim carries the bridge.
  _reproject() {
    const d = this._dim, path = this._crossPath;
    let count = 0, cx = 0, cy = 0, cz = 0;
    for (const node of this._nodes) {
      if (node.type === 'oracle' || node.type === 'folder') continue;
      const inContainer = path.every((p, k) => node.segs[k] === p);
      if (!inContainer) { node.relevance = 0; continue; }
      node.home = homeAtDepth(node.segs, node.id, d);
      if (node.relevance < 0.35) node.relevance = 0.35;
      count++; cx += node.home[0]; cy += node.home[1]; cz += node.home[2];
    }
    if (count > 0) {
      this._cam.focalT = [cx / count, cy / count, cz / count];
      this._cam.rT = Math.max(30, Math.min(110, 35 + Math.sqrt(count) * 6));
    }
    this._rebuildEdges();
  }

  _ingestOracle(ans) {
    if (!ans || !ans.answer) return;
    // Remove previous oracle node
    this._nodes = this._nodes.filter(n => n.type !== 'oracle');
    // Place oracle node at centroid of cited source nodes
    const cited = this._nodes.filter(n => ans.source_cids?.includes(n.id));
    const cx = cited.length ? cited.reduce((s, n) => s + n.pos[0], 0) / cited.length : 0;
    const cy = cited.length ? cited.reduce((s, n) => s + n.pos[1], 0) / cited.length : 15;
    const cz = cited.length ? cited.reduce((s, n) => s + n.pos[2], 0) / cited.length : 0;
    this._nodes.push({
      id: 'oracle:' + Date.now(),
      pos: [cx, cy + 12, cz],
      vel: v3.mk(),
      home: [cx, cy + 12, cz],
      label: ans.answer.slice(0, 80).replace(/\n/g, ' '),
      source: 'oracle://mind',
      segs: ['oracle', 'mind'],
      relevance: 1,
      type: 'oracle',
      col: [0.50, 1.00, 0.81],  // #7fffcf
      opacity: 0,
      answer: ans,
    });
    this._rebuildEdges();
    this._cam.focalT = [cx, cy + 6, cz];
    this._cam.rT = 60;
  }

  _rebuildEdges() {
    // Connect nodes sharing ≥1 dimensional segment (the z=x·y gravity)
    const active = this._nodes
      .filter(n => n.type === 'vault' || n.type === 'oracle')
      .sort((a, b) => b.relevance - a.relevance)
      .slice(0, 200);

    const pairs = [];
    outer:
    for (let i = 0; i < active.length; i++) {
      for (let j = i + 1; j < active.length; j++) {
        const a = active[i], b = active[j];
        if (a.segs.some(s => b.segs.includes(s))) {
          pairs.push(i, j);
          if (pairs.length >= 2000) break outer;
        }
      }
    }
    this._edgeActive = active;
    this._edgePairs = pairs;
  }

  // ── Force simulation — gradient of z=x·y field ─────────────────────────────

  _stepForces() {
    const all = this._nodes;
    if (!all.length) return;

    // Only simulate active nodes; cap at 250 to stay O(n²) safe
    const sim = all.filter(n => n.relevance > 0.04).slice(0, 250);
    const n = sim.length;

    for (let i = 0; i < n; i++) {
      const a = sim[i];

      // Repulsion from all other nodes (inverse-square field)
      for (let j = 0; j < n; j++) {
        if (i === j) continue;
        const b = sim[j];
        const dx = a.pos[0] - b.pos[0], dy = a.pos[1] - b.pos[1], dz = a.pos[2] - b.pos[2];
        const r2 = dx * dx + dy * dy + dz * dz;
        if (r2 < 0.01 || r2 > 1800) continue;
        const r = Math.sqrt(r2), f = 130 / r2;
        a.vel[0] += dx / r * f;
        a.vel[1] += dy / r * f;
        a.vel[2] += dz / r * f;
      }

      // Home pull — nodes drift toward their dimensional coordinates
      const kh = 0.007;
      a.vel[0] += (a.home[0] - a.pos[0]) * kh;
      a.vel[1] += (a.home[1] - a.pos[1]) * kh;
      a.vel[2] += (a.home[2] - a.pos[2]) * kh;

      // Relevance float — high-z nodes drift toward camera focal (the y vector pulls them)
      if (a.relevance > 0.5) {
        const f = this._cam.focal;
        const kf = 0.012 * a.relevance;
        a.vel[0] += (f[0] - a.pos[0]) * kf;
        a.vel[1] += (f[1] - a.pos[1]) * kf;
        a.vel[2] += (f[2] - a.pos[2]) * kf;
      }

      // Damping
      a.vel[0] *= 0.80; a.vel[1] *= 0.80; a.vel[2] *= 0.80;

      // Integrate position
      a.pos[0] += a.vel[0]; a.pos[1] += a.vel[1]; a.pos[2] += a.vel[2];

      // Bounds — keep within the manifold
      for (let k = 0; k < 3; k++) {
        if (a.pos[k] > 220) { a.pos[k] = 220; a.vel[k] *= -0.4; }
        if (a.pos[k] < -220) { a.pos[k] = -220; a.vel[k] *= -0.4; }
      }
    }
  }

  // ── Camera — smooth spherical lerp (1-0-1 bridge: never snaps) ─────────────

  _lerpCamera() {
    const c = this._cam, s = 0.055;  // smoothing factor — the bridge traversal rate
    c.theta += (c.thetaT - c.theta) * s;
    c.phi += (c.phiT - c.phi) * s;
    c.r += (c.rT - c.r) * s;
    c.focal[0] += (c.focalT[0] - c.focal[0]) * s;
    c.focal[1] += (c.focalT[1] - c.focal[1]) * s;
    c.focal[2] += (c.focalT[2] - c.focal[2]) * s;
  }

  _camEye() {
    const c = this._cam;
    return [
      c.focal[0] + c.r * Math.cos(c.phi) * Math.sin(c.theta),
      c.focal[1] + c.r * Math.sin(c.phi),
      c.focal[2] + c.r * Math.cos(c.phi) * Math.cos(c.theta),
    ];
  }

  _vp() {
    const eye = this._camEye();
    const view = m4lookAt(eye, this._cam.focal, [0, 1, 0]);
    const proj = m4persp(Math.PI / 3, this._w / Math.max(1, this._h), 0.5, 2000);
    return m4mul(proj, view);
  }

  // ── Opacity update ──────────────────────────────────────────────────────────

  _updateOpacities() {
    const eye = this._camEye();
    for (const n of this._nodes) {
      let target;
      if (n.type === 'oracle') {
        target = 0.90 + Math.sin(this._t * 1.8) * 0.07;  // gentle pulse
      } else if (n.id === this._nodes[this._sel]?.id) {
        target = 1.0;
      } else {
        const d = v3.dist(n.pos, eye);
        const depthFade = Math.max(0, 1 - d / 420);
        target = Math.max(0.04, n.relevance * depthFade);
      }
      n.opacity += (target - n.opacity) * 0.07;
    }
  }

  // ── GPU upload ──────────────────────────────────────────────────────────────

  _uploadNodes() {
    const gl = this._gl; if (!gl || !this._nodes.length) return;
    const FLOATS = 9;  // pos[3] sz[1] col[4] type[1]
    const buf = new Float32Array(this._nodes.length * FLOATS);
    const t = this._t;
    const selId = this._nodes[this._sel]?.id;

    for (let i = 0; i < this._nodes.length; i++) {
      const n = this._nodes[i];
      const off = i * FLOATS;
      buf[off] = n.pos[0]; buf[off + 1] = n.pos[1]; buf[off + 2] = n.pos[2];
      let sz;
      if (n.id === selId) sz = 9.0 + Math.sin(t * 3.5) * 1.2;
      else if (n.type === 'oracle') sz = 7.0 + Math.sin(t * 2.2) * 0.9;
      else if (n.type === 'folder') sz = 6.5 + Math.sin(t * 1.4) * 0.4;
      else if (i === this._hov) sz = 7.5;
      else sz = 2.0 + n.relevance * 3.0;
      buf[off + 3] = sz;
      const [r, g, b] = n.col;
      const boost = (n.id === selId) ? 1.35 : (n.type === 'oracle' ? 1.15 : 1.0);
      buf[off + 4] = Math.min(1, r * boost);
      buf[off + 5] = Math.min(1, g * boost);
      buf[off + 6] = Math.min(1, b * boost);
      buf[off + 7] = n.opacity;
      buf[off + 8] = n.typeId ?? 0;  // 0=circle  1=file-card  2=folder
    }

    gl.bindBuffer(gl.ARRAY_BUFFER, this._buf.nodeVBO);
    gl.bufferData(gl.ARRAY_BUFFER, buf, gl.DYNAMIC_DRAW);
  }

  _uploadEdges() {
    const gl = this._gl;
    const active = this._edgeActive, pairs = this._edgePairs;
    if (!gl || !active || !pairs || !pairs.length) return;

    const buf = new Float32Array((pairs.length / 2) * 2 * 4);
    let vi = 0;
    for (let e = 0; e < pairs.length; e += 2) {
      const a = active[pairs[e]], b = active[pairs[e + 1]];
      if (!a || !b) continue;
      const alpha = Math.min(a.opacity, b.opacity) * 0.5;
      if (alpha < 0.02) continue;
      buf[vi++] = a.pos[0]; buf[vi++] = a.pos[1]; buf[vi++] = a.pos[2]; buf[vi++] = alpha;
      buf[vi++] = b.pos[0]; buf[vi++] = b.pos[1]; buf[vi++] = b.pos[2]; buf[vi++] = alpha;
    }

    gl.bindBuffer(gl.ARRAY_BUFFER, this._buf.edgeVBO);
    gl.bufferData(gl.ARRAY_BUFFER, buf.subarray(0, vi), gl.DYNAMIC_DRAW);
    this._edgeCount = vi / 4;
  }

  // ── Draw ────────────────────────────────────────────────────────────────────

  _drawEdges(vp) {
    const gl = this._gl;
    if (!this._edgeCount) return;
    gl.useProgram(this._prog.edge);
    gl.uniformMatrix4fv(gl.getUniformLocation(this._prog.edge, 'u_vp'), false, vp);
    gl.bindVertexArray(this._buf.edgeVAO);
    gl.drawArrays(gl.LINES, 0, this._edgeCount);
    gl.bindVertexArray(null);
  }

  _drawNodes(vp) {
    const gl = this._gl;
    if (!this._nodes.length) return;
    gl.useProgram(this._prog.node);
    gl.uniformMatrix4fv(gl.getUniformLocation(this._prog.node, 'u_vp'), false, vp);
    gl.bindVertexArray(this._buf.nodeVAO);
    gl.drawArrays(gl.POINTS, 0, this._nodes.length);
    gl.bindVertexArray(null);
  }

  _drawLabels(vp) {
    const ctx = this._lbctx; if (!ctx) return;
    ctx.clearRect(0, 0, this._w, this._h);

    // Dimensional breadcrumb — where the crossings have taken you (z -> x descents)
    if (this._crossPath.length) {
      ctx.textAlign = 'left';
      ctx.font = '11px system-ui,sans-serif';
      ctx.fillStyle = 'rgba(127,255,207,0.85)';
      ctx.fillText('◈ ' + this._crossPath.join('  ›  '), 12, 20);
      ctx.font = '9px system-ui,sans-serif';
      ctx.fillStyle = 'rgba(140,160,180,0.55)';
      ctx.fillText('right-click to ascend a dimension', 12, 34);
    }

    const selId = this._nodes[this._sel]?.id;

    for (let i = 0; i < this._nodes.length; i++) {
      const n = this._nodes[i];
      const isHov = (i === this._hov);
      const isSel = (n.id === selId);
      if (n.opacity < 0.3 && !isHov && !isSel) continue;

      const s = this._project(n.pos, vp);
      if (!s) continue;

      if (isSel || isHov || n.type === 'oracle' || n.type === 'folder') {
        ctx.font = `${isSel ? 12 : 11}px system-ui,sans-serif`;
        ctx.fillStyle = `rgba(212,208,200,${Math.max(n.opacity, 0.9)})`;
        const label = n.label.slice(0, 52) + (n.label.length > 52 ? '\u2026' : '');
        ctx.fillText(label, s[0] + 11, s[1] + 4);
        if (n.type === 'oracle') {
          ctx.font = '9px system-ui,sans-serif';
          ctx.fillStyle = 'rgba(127,255,207,0.7)';
          ctx.fillText('\u25C8 oracle', s[0] + 11, s[1] + 16);
        } else if (n.type === 'folder') {
          ctx.font = '9px system-ui,sans-serif';
          ctx.fillStyle = 'rgba(240,210,80,0.65)';
          ctx.fillText(`${n.childCount || '?'} items`, s[0] + 11, s[1] + 16);
        }
      } else if (n.relevance > 0.65) {
        // Subtle namespace label for high-relevance nodes
        const seg = n.segs[n.segs.length - 1] || '';
        ctx.font = '9px system-ui,sans-serif';
        ctx.fillStyle = `rgba(74,158,255,${n.opacity * 0.6})`;
        ctx.fillText(seg, s[0] + 7, s[1] + 3);
      }
    }

    // Hint when empty
    if (!this._nodes.length) {
      ctx.font = '13px system-ui,sans-serif';
      ctx.fillStyle = 'rgba(102,102,120,0.5)';
      ctx.textAlign = 'center';
      ctx.fillText('Move the lens through your vault', this._w / 2, this._h / 2);
      ctx.textAlign = 'left';
    }

    this._drawCursor(ctx);
  }

  // 3D cursor glyph — drawn on the label canvas each frame
  _drawCursor(ctx) {
    const x = this._mx, y = this._my;
    if (x === 0 && y === 0) return;
    ctx.save();
    if (this._hov >= 0 && this._vpLast) {
      // Targeting ring + tick marks around hovered node
      const s = this._project(this._nodes[this._hov].pos, this._vpLast);
      if (s) {
        ctx.strokeStyle = 'rgba(74,158,255,0.65)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.arc(s[0], s[1], 19, 0, Math.PI * 2);
        ctx.stroke();
        for (let a = 0; a < Math.PI * 2; a += Math.PI / 2) {
          const ox = Math.cos(a), oy = Math.sin(a);
          ctx.beginPath();
          ctx.moveTo(s[0] + ox * 14, s[1] + oy * 14);
          ctx.lineTo(s[0] + ox * 23, s[1] + oy * 23);
          ctx.stroke();
        }
      }
    } else {
      // Crosshair + small ring
      const sz = 8;
      ctx.strokeStyle = 'rgba(74,158,255,0.45)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(x - sz, y); ctx.lineTo(x - 3, y);
      ctx.moveTo(x + 3, y); ctx.lineTo(x + sz, y);
      ctx.moveTo(x, y - sz); ctx.lineTo(x, y - 3);
      ctx.moveTo(x, y + 3); ctx.lineTo(x, y + sz);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(x, y, 3, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.restore();
  }

  // Project world position → screen coordinates
  _project(worldPos, vp) {
    const x = worldPos[0], y = worldPos[1], z = worldPos[2];
    const cx = vp[0] * x + vp[4] * y + vp[8] * z + vp[12];
    const cy = vp[1] * x + vp[5] * y + vp[9] * z + vp[13];
    const cw = vp[3] * x + vp[7] * y + vp[11] * z + vp[15];
    if (cw <= 0) return null;
    return [(cx / cw * 0.5 + 0.5) * this._w, (-cy / cw * 0.5 + 0.5) * this._h];
  }

  // ── Interaction ─────────────────────────────────────────────────────────────

  _onMove(e) {
    const r = this._glc.getBoundingClientRect();
    this._mx = e.clientX - r.left; this._my = e.clientY - r.top;

    if (this._drag) {
      const dx = e.clientX - this._dragX, dy = e.clientY - this._dragY;
      if (Math.abs(dx) > 2 || Math.abs(dy) > 2) this._dragMoved = true;
      this._cam.thetaT = this._dragTheta - dx * 0.005;
      this._cam.phiT = Math.max(-1.35, Math.min(1.35, this._dragPhi + dy * 0.005));
      return;
    }

    // Pick nearest node within 28px screen-space radius
    const vp = this._vp();
    let best = -1, bestD = 28;
    for (let i = 0; i < this._nodes.length; i++) {
      if (this._nodes[i].opacity < 0.08) continue;
      const s = this._project(this._nodes[i].pos, vp);
      if (!s) continue;
      const d = Math.hypot(s[0] - this._mx, s[1] - this._my);
      if (d < bestD) { bestD = d; best = i; }
    }
    this._hov = best;
    this._glc.style.cursor = 'none';  // custom cursor drawn on label canvas
  }

  _onDown(e) {
    if (e.button !== 0) return;
    this._drag = true; this._dragMoved = false;
    this._dragX = e.clientX; this._dragY = e.clientY;
    this._dragTheta = this._cam.thetaT;
    this._dragPhi = this._cam.phiT;
  }

  _onUp() { this._drag = false; }

  _onClick(e) {
    // Suppress click if this was a drag
    if (this._dragMoved) return;
    if (this._hov < 0) return;

    const n = this._nodes[this._hov];
    this._sel = this._hov;

    if (n.type === 'folder') {
      // Dimensional traversal: explode the folder
      this._explodeFolder(n.folderKey);
      return;
    }

    // File / vault / oracle node: open it (host) AND cross into its dimension (z -> x).
    if (this._onNodeSelectCb) this._onNodeSelectCb(n);
    this._crossInto(n);
  }

  _onWheel(e) {
    this._cam.rT = Math.max(12, Math.min(250, this._cam.rT + e.deltaY * 0.18));
  }

  _showFallback() {
    const ctx = this._lbc?.getContext('2d'); if (!ctx) return;
    ctx.fillStyle = 'rgba(74,158,255,0.7)';
    ctx.font = '13px system-ui,sans-serif';
    ctx.fillText('WebGL2 required for the 3D manifold view.', 20, 40);
  }
}
