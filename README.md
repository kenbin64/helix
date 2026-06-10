# HELIX

> The life search engine you own forever.
>
> **One payment. One download. One life. Yours.**

---

## Read these, in this order

1. [`MANIFESTO.md`](MANIFESTO.md) — the promises. Public-facing. Caveman-readable. Start here.
2. [`GOVERNANCE.md`](GOVERNANCE.md) — the constitutional axioms (§α, §β, §0, §1–§11). The doctrine.
3. [`ARCHITECTURE.md`](ARCHITECTURE.md) — how the promises are kept by construction.
4. [`helix.manifold.json`](helix.manifold.json) — the formal spec. Source of truth for structure.
5. [`LINEAGE.md`](LINEAGE.md) — what HELIX inherits from the Tiresias prototype.
6. [`LICENSE.md`](LICENSE.md) — Apache 2.0 (from the first commit) + the perpetual-license addendum.
7. [`decisions/`](decisions/) — locked decision records (methodology, v0.1 scope, economic model).

**Authority:**
- For *intent* conflicts, `GOVERNANCE.md` wins.
- For *structural* conflicts, `helix.manifold.json` wins.
- `ARCHITECTURE.md` mediates in prose; update it when either wins.

---

## Status

**v0.0.46-dev — doctrine locked; local ingest/search CLI running; 3D manifold search GUI in progress.**

Doctrine is locked and the local ledger loop (ingest, search, stats) runs on your machine. A 3D manifold search GUI (Tauri) is in active development; the full desktop shell remains phased work.

### Local quickstart (test on this computer)

```powershell
cargo test --workspace
cargo run -p helix-shell -- ingest README.md --vault .helix-test
cargo run -p helix-shell -- search manifold --vault .helix-test --limit 5
cargo run -p helix-shell -- search manifold --vault .helix-test --limit 5 --json
cargo run -p helix-shell -- stats --vault .helix-test
```

Expected behavior:
- `ingest` reports entry count and vault path.
- `search` returns matching snippets with CID and source path.
- `search --json` returns machine-readable hits for shell/UI wiring.
- `stats` prints total entries in the selected vault.

Notes:
- Recursive ingest skips common build/cache folders (`target`, `node_modules`, `.git`, `.helix*`, etc.).
- Binary-like files are filtered out during ingest to keep search quality high.

### Local social loop quickstart (Bluesky auth + HTTP)

```powershell
$env:BLUESKY_APP_PASSWORD="<your-app-password>"
cargo run -p helix-shell -- connect-bluesky ken.example --vault .helix-social
cargo run -p helix-shell -- publish-bluesky ken.example "hello manifold" --vault .helix-social
cargo run -p helix-shell -- archive-bluesky ken.example p123 https://bsky.app/profile/ken.example/post/p123 "owned note" --owned --vault .helix-social
cargo run -p helix-shell -- archive-bluesky ken.example p124 https://bsky.app/profile/other/post/p124 "lens note" --vault .helix-social
cargo run -p helix-shell -- search social://bluesky --vault .helix-social --limit 20
```

Expected behavior:
- `connect-bluesky` authenticates against Bluesky and records local connection metadata.
- `publish-bluesky` records a local queued event first, then dispatches to Bluesky via HTTP and records sent/failed outcome.
- `archive-bluesky --owned` stores authored records; default mode stores a lens record.
- `search social://bluesky` finds social events via source URI matching.

---

## What HELIX is in one sentence

A personal search engine for your digital life — that also **publishes** outward (compose once, send to many platforms), **organizes** inward (every post you send, every reply you get, every timeline you read, and every document you drag in lands in your own encrypted, content-addressed ledger on your own device), and **searches** across all of it — for $30 once (free copies via comp code for family and beta testers), source open from the first commit, no server in the middle.

## Who it's for first

Two real people:

- **The publisher** — writes a lot, posts to Bluesky and Mastodon, wants one inbox for replies and one search box for everything.
- **The organizer** — new computer, years of unsorted documents, wants to drag the mess in, type a word, find the file.

Same binary. Same UI. Different vantages on the same ledger.

## What HELIX is not

- Not a social network.
- Not a cloud service.
- Not a subscription.
- Not "freemium".
- Not a startup.
- Not VC-funded.
- Not seeking your data.

---

## The carrier is the math

A radio wave carries music and Wolfman Jack's voice. That wave is itself a coordinate on a manifold — the fabric of spacetime. Cut the transmitter and the music stops, because the music's coordinates on spacetime needed an active broadcaster.

HELIX is the same architecture with one substitution: your life rides on a **pure-math manifold** whose carrier equation is `z = x · y`, instead of an electromagnetic wave riding on spacetime. The advantage: nobody owns the equation, nobody operates the transmitter (math doesn't need one — `z = x · y` is true whether anyone is looking or not), nobody can pull the plug.

Put plainly: CPU and GPU are doing math, not "handling media directly." They evaluate coordinates and transforms; the result is rendered outward as video frames, text glyphs, music waveforms, and document views.

That math is also the decision engine: HELIX can derive logic gates, truth tables, regex-style pattern flow, determination graphs, and decision trees from `z = x · y` inflection points, contours, coordinate regions, and angles.

This is also why people say the manifold can "hold more than atoms in the universe": they mean addressable coordinate states, not physical atoms. Lock-and-key is native here: a key is valid when its coordinate lands inside the gate-defined region.

The platforms — Bluesky, Mastodon, YouTube, your cloud drive — are receivers tuned to a slice of the same math. They can stop receiving any time. The math keeps existing. See [`GOVERNANCE.md`](GOVERNANCE.md) §α–§0 for the constitutional axioms and §12 for the Mirror Principle that makes this concrete.

Operationally, this means HELIX continuously mirrors every platform you connect, every folder you point it at, and every device you sync to, into one local ledger. You then interact with the *mirror*, not the platforms. Platforms become renderers; your life lives on the manifold. A ban, a deletion, an outage, the platform ceasing to exist — none of it touches what's on the manifold.

With one important boundary: HELIX archives **your** work — anything you author or control, including channel uploads, social posts, the book you're writing, the video you're editing, captured every step of the way. For **other people's** work that you engaged with (a YouTube video you watched, an article you read), HELIX keeps a **lens** — a live pointer back to where the work lives, plus your own notes — but not the work itself. No sense clogging up your computer with other people's stuff you can already get from the internet. Did you make it, or do you control where it lives? If either, HELIX keeps it. If neither, HELIX keeps the lens to it. See [`GOVERNANCE.md`](GOVERNANCE.md) §13.

Final admission rule: a claim is added to HELIX only when it is thoroughly tested and proven; otherwise it stays a hypothesis.
