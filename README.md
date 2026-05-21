# HELIX

> The life search engine you own forever.
>
> **One payment. One download. One life. Yours.**

---

## Read these, in this order

1. [`MANIFESTO.md`](MANIFESTO.md) — the promises. Public-facing. Read first.
2. [`ARCHITECTURE.md`](ARCHITECTURE.md) — how the promises are kept by construction.
3. [`helix.manifold.json`](helix.manifold.json) — the formal spec. Source of truth.
4. [`LICENSE.md`](LICENSE.md) — Apache 2.0 + the perpetual-license addendum.

If `ARCHITECTURE.md` and `helix.manifold.json` disagree, **the JSON wins**.

---

## Status

**v0 — spec-locked, pre-implementation.**

There is no code yet. There is a complete, internally consistent design. Before any Rust is written, the spec must survive review by:

- one cryptographer (review §3 + §7 of `ARCHITECTURE.md`),
- one P2P/libp2p practitioner (review §2 + §4),
- one child-safety lawyer (review §3 age-tier mechanics),
- one user who has lived through a deplatforming (review `MANIFESTO.md` against their experience).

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

See `ARCHITECTURE.md §0` for what falls out of that.
