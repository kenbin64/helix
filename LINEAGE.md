# HELIX Lineage

> **HELIX inherits its validated paradigm from the Tiresias prototype.**
> Tiresias proved the math works. HELIX productizes it.

---

## What Tiresias is

Tiresias is a Python research prototype living at `c:\workspace\src\` (Ken Bingham, 2025–2026). It is not a product; it is a paradigm validator. Its purpose was to demonstrate that the ButterflyFX Diamond doctrine — *substrates communicating only through shared coordinate surfaces, governed by `z = x · y`* — is a viable foundation for a real information system.

Tiresias answered "yes." HELIX is what comes after the answer.

## What HELIX inherits

| From Tiresias | Carried into HELIX |
|---|---|
| `manifold.py` — coordinate algebra over `z = x · y` and `z = x · y²` | `helix-core` crate: `Coord`, `Vantage`, `Surface`, `step()`, `observe()` |
| `star_of_david.py` — six-saddle inscription in unit cube | HELIX visual identity (static seal) and cube-geometry doctrine |
| `lens_compiler.py` — vantage-relative projection from coordinate to view | The Manifold Spreadsheet's view-mode switching (vantage as first-class) |
| `oracle.py` — gradient-field reasoning over indexed coordinates | `helix-oracle` crate: on-device LLM as gradient evaluator |
| `dashboard.py` — multi-view surfacing of coordinate state | `helix-shell` Manifold Spreadsheet UI |
| `connectors/` — read-only adapters to external archives | `helix-ingest` sub-crates |
| `demos/` — end-to-end paradigm proofs (cross-source query, retroactive lens, observed-absence, promotion) | HELIX integration test corpus and acceptance demos |
| `tests/` — `test_pose1.py` through `test_pose7.py` (one test per dimensional rank) | HELIX test layout: one test crate per dimensional rank |
| `docs/PARADIGM.md`, `docs/TIRESIAS_THESIS.md` | Source material for `GOVERNANCE.md` §α–§11 |

## What HELIX does NOT inherit

- **Python.** HELIX is Rust. Python served the prototype; it does not serve a ≤15 MB cross-platform binary.
- **Research-grade ergonomics.** Tiresias is for the author; HELIX is for any human with a computer.
- **Server-class assumptions.** Tiresias runs on a developer's workstation; HELIX runs on a phone, a TV, a VR headset, a decade-old laptop.
- **The MCP server (`mcp_vps.py`).** HELIX operates no service. Period.
- **The "promote" CLI step (`promote.py`).** HELIX has no promotion ceremony separate from observation (§β) — observing a coordinate from a higher-rank vantage *is* the promotion.

## What HELIX adds that Tiresias does not have

- **Identity & age tiers** — `helix-identity` crate (Ed25519 + Shamir 4-of-5 + ISO/IEC 18013-5 mDL + BBS+ selective disclosure).
- **Authorship anchoring** — `helix-provenance` crate (OpenTimestamps → Bitcoin block chain).
- **Untraceable addressing** — HUID + salted CID per `ARCHITECTURE.md §3.2`.
- **P2P mesh** — `helix-mesh` crate (libp2p over QUIC+Noise XX; public IPFS DHT for rendezvous).
- **Publishing** — `helix-publish` crate (Bluesky, Mastodon, then platform-by-platform).
- **Shell** — `helix-shell` crate (Tauri 2.0 host) + vanilla JS/WebGL2/Web Audio UI.
- **Encrypted ledger** — `helix-ledger` crate (SQLite + SQLCipher + FTS5 + sqlite-vec + R-tree + LMDB sidecar).
- **The Trinity locks** — §α (Observer), §β (Dimensional Programming), §0 (Prime Axiom) — surfaced explicitly in `GOVERNANCE.md`. Tiresias practiced them; HELIX names them.

## Provenance of the locks

The five pillars and twelve governance principles (§α + §β + §0 + §1–§11) were arrived at by iterative axiom-locking dialogue during the HELIX design phase. Tiresias's existence served as the ratifying instance: every proposed axiom was tested against "does Tiresias do this?" before being locked. The lock-set is therefore not speculation — it is the *crystallization* of a working paradigm into doctrine.

## Why this lineage matters legally and culturally

- **Apache 2.0 from day 0** (see `decisions/0002-economic-model.md`). Tiresias was unlicensed personal research; HELIX is open from first commit. The lineage is fully attributable, fully forkable, fully auditable.
- **No "vapor"** — Tiresias is real, runnable Python that an auditor can clone, run, and verify the math against. Anyone questioning HELIX's foundational claims can verify them against the prototype.
- **The author has done this once already.** HELIX is not a first attempt at a hard problem; it is the second attempt, learning from the first.
