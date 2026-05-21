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

A downloadable app that ingests your whole digital life (Facebook, Gmail, iMessage, camera roll, browser history, health data, financial records, every platform export you can pull), encrypts it on your devices, indexes it, lets you search it with an on-device AI, syncs across your devices peer-to-peer with no server in the middle, and republishes anywhere — all for $30 once, forever, with the source open and the binary reproducible.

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

See [`GOVERNANCE.md`](GOVERNANCE.md) §α–§0 for the constitutional axioms and `ARCHITECTURE.md` §0.1 for the implementation consequence.
