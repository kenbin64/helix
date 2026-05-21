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

**v0.0.2 — lock-set sealed, pre-implementation.**

Doctrine complete. Source open from the first commit (Apache 2.0). Implementation has not yet begun; v0.1 scope is locked in [`decisions/0001-v01-scope.md`](decisions/0001-v01-scope.md).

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

## The geometry, not the wave

Every system before HELIX is **radio**: a transmitter pushes a signal through a medium to a receiver. Lose the transmitter, lose the signal.

HELIX is **geometry**. Information is a coordinate on a manifold, not a signal in flight. Nobody owns a coordinate. Nobody can subpoena `z = x · y`.

Operationally, this means HELIX continuously mirrors every platform you connect (Bluesky, Mastodon, …), every folder you point it at, and every device you sync to, into one local ledger. You then interact with the *mirror*, not the platforms. Platforms become renderers; your data lives on your hard drive. A ban, a deletion, an outage, the platform ceasing to exist — none of it touches what's on the manifold. See [`GOVERNANCE.md`](GOVERNANCE.md) §α–§0 for the constitutional axioms and §12 for the Mirror Principle that makes this concrete.

With one important boundary: HELIX archives **your** work — your photos, your videos, your documents, your posts — in full, forever. For **other people's** work that you engaged with (a YouTube video you watched, an article you read), HELIX keeps a **lens** — a live pointer back to where the work lives, plus your own notes — but not the bytes. No sense clogging up your computer with other people's stuff you can already get from the internet. Did you make it? HELIX keeps it. Did somebody else make it? HELIX keeps the lens to it. See [`GOVERNANCE.md`](GOVERNANCE.md) §13.
