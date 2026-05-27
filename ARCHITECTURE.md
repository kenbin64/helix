# HELIX Architecture

> **Status:** v0.0.39-dev — Tauri 2.0 GUI scaffold wired; CLI bridge active.
> **Audience:** the implementer (you, future-you, contributors).
> **Read order:** [`MANIFESTO.md`](MANIFESTO.md) for promises → [`GOVERNANCE.md`](GOVERNANCE.md) for axioms → this document for the how → [`helix.manifold.json`](helix.manifold.json) for the formal spec.
> **Authority:** for intent conflicts, `GOVERNANCE.md` wins. For structural conflicts, `helix.manifold.json` wins. This document mediates between them in prose.

---

## §0 — The Trinity (from `GOVERNANCE.md`)

Everything below presupposes the three constitutional axioms. Implementers must internalize them before reading further; nothing in this document makes sense otherwise.

- **§α — Observer Axiom.** A point of reference creates a dimension. The dimension is the totality of what can be beheld from that point of reference. Every API call, every UI view, every substrate occupies a vantage; coordinates are vantage-relative; there is no global view.
- **§β — Dimensional Programming Axiom.** Observe, do not instantiate. Coordinates exist in potential and are addressed, not created. The product `z = x · y` is given for free by the manifold's mathematics. HELIX has no constructors, no allocators, no schema, no class hierarchy, no state mutation.
- **§0 — Prime Axiom.** `z = x · y`. Then `z` becomes the next `x` (§11 bijection). This is the *one* operation. Every visible behavior is composed of `step(x, y, surface)` at different surfaces, from different vantages.

**Stand somewhere. Look at a pair. The product is given.** Everything below is a consequence.

---

## §0.1 — The Geometry, Not The Wave

Every system that came before HELIX is **radio**: a transmitter pushes a signal through a medium to a receiver. Centralized social media, federated social media, message buses, webhooks, pub/sub, RPC — all radio. The information is *in transit*. Lose the transmitter and the signal ceases to exist.

HELIX is **geometry**. Information is not transmitted; it is *placed* — as a coordinate on a manifold surface. The governing equation

$$z = x \cdot y$$

is not a metaphor and not a UI flourish. It is the literal architectural contract:

- `x` — a lived event (post, photo, DM, receipt, heartbeat). Content-addressed by `blake3`, signed by the author's Ed25519 key. Immutable.
- `y` — an intent (a query, a publish-target, a life-phase, a guardian-shard configuration). Held by the observer at the moment of observation.
- `z` — the rendered surface (search result, published artefact, unlocked capability, AI answer). **Computed, never stored.** Same `x` under a new `y` yields a new `z` with zero ledger writes.

**Consequences that fall out of this and dictate every implementation choice below:**

1. There is no transmitter to seize. Publishers are *renderers facing the surface*, not gatekeepers of the channel.
2. Search has no server. Slicing the surface at `y` is a local computation over a local index.
3. Sync is *convergence*, not message-passing. Devices hold partial reconstructions of the same surface; CRDT math guarantees they agree.
4. Identity is a *fixed point*, not a credential. The Ed25519 root key is the singular coordinate every other coordinate of yours points back to.
5. Deplatforming is a category error. You cannot ban a coordinate.

**Anyone proposing webhooks, Kafka, a relay server, an "event bus", a callback, a phone-home, or a centralized index has misread §0.** Send them back here.

### Role rotation (the doctrinal ground)

An `x` is not a type — it is a **coordinate role**. Any addressable thing can stand in the `x` slot when observed. Yesterday's `z` (an answer HELIX surfaced) becomes today's `x` (the seed of the next question). The ledger records this rotation; that is what makes HELIX feel like a *second brain* instead of a search box.

### Three point states

Every coordinate in HELIX lives in one of three states:

| State | Meaning | Example |
|---|---|---|
| **Potential** | Exists in raw form, not yet addressable | A photo still inside an un-imported Facebook export |
| **Null** | Addressable (has a CID) but no `y` has touched it | An indexed message no query has hit |
| **Manifest** | Queried under some `y`; a `z` was rendered | The message you just searched for — *and the access itself becomes a new `x`* |

### The frame contract (strict, in this order)

Every substrate, every tick:

$$\text{SAMPLE} \to \text{EVALUATE} \to \text{PUBLISH} \to \text{RENDER}$$

- **SAMPLE** — read inbound coordinates from the surfaces you subscribe to.
- **EVALUATE** — compute. No I/O on other substrates' surfaces.
- **PUBLISH** — write to *your own* surface (the registry is single-writer per surface, multi-reader, double-buffered: frame N's writes are visible at frame N+1).
- **RENDER** — externalize (paint pixels, push to a platform, stream LLM tokens).

**Substrates never call each other.** They publish to and read from named surfaces via the Registry. No callbacks. No event bus. No queues. This is non-negotiable; it is the only thing that keeps the system from rotting into a distributed monolith.

---

## §1 — The 7-Layer Helix → 7 Substrates

The dimensional helix from the ButterflyFX paradigm maps 1:1 onto HELIX's seven substrates. Each owns exactly one domain. Each publishes exactly one surface.

| # | Layer | Substrate | Domain | Surface (read by) |
|---|---|---|---|---|
| 1 | **SPARK** | `identity` | Ed25519 root keypair, Shamir shards, age-tier configuration | `identity.surface` → *all substrates* |
| 2 | **MIRROR** | `ingesters` | Reflect external archives (FB DTYI, IG, TikTok, X, Gmail, Takeout, iMessage, WhatsApp, Discord, Reddit, Substack, browser history, screenshots, camera roll, health, financial CSVs) inward | `ledger.inbound` → `ledger` |
| 3 | **RELATION** | `ledger` | Append-only encrypted CRDT of every `x`. The canonical surface. | `ledger.surface` → `index`, `mesh`, `publishers` |
| 4 | **FORM** | `index` | Structure / curvature over the ledger: FTS5 + sqlite-vec + R-tree + temporal | `index.surface` → `oracle`, `ui` |
| 5 | **LIFE** | `mesh` | Time-curves of identity across devices: libp2p P2P sync, LAN discovery, CRDT deltas | `mesh.surface` → `ledger` (writes via inbound) |
| 6 | **MIND** | `oracle` | Gradient field over index: on-device LLM (llama.cpp + Phi-3.5-mini-Q4 default), embeddings, answer synthesis | `oracle.surface` → `ui`, `publishers` |
| 7 | **COMPLETION** | `publishers` | Render canonical `x` to external platform `y`s (X, Bluesky, Mastodon, LinkedIn, Substack, YouTube, TikTok, IG, RSS, IPFS) — and re-ingest the resulting `z` as a new `x` (loop closure) | `publishers.surface` → `ledger.inbound` |

The UI (`shell`) is not a substrate — it is the **renderer of last resort** and lives in the RENDER phase of the frame. It reads from any surface; it writes only to `ui.input` (which `identity` and `publishers` sample).

---

## §2 — Stack

### Core (Rust workspace)

```
helix/
├── crates/
│   ├── helix-core/        # Coord, Vantage, Surface, step(), observe(), Registry, frame loop
│   ├── helix-identity/    # Ed25519, Shamir, age tiers, mDL verifier
│   ├── helix-ledger/      # SQLite encrypted, CRDT (Automerge), blake3 CIDs, HUID + cid_salt
│   ├── helix-ingest/      # one sub-crate per source format
│   │   ├── facebook/      # DTYI ZIP → ledger
│   │   ├── instagram/
│   │   ├── google-takeout/
│   │   └── ... (lazy-loaded)
│   ├── helix-index/       # FTS5 + sqlite-vec + R-tree adapters
│   ├── helix-mesh/        # libp2p, Kademlia DHT rendezvous, BLE+mDNS LAN
│   ├── helix-oracle/      # llama.cpp bindings, embedding pipeline
│   ├── helix-publish/     # one sub-crate per platform
│   ├── helix-provenance/  # OpenTimestamps batcher + verify CLI (Bitcoin anchor)
│   └── helix-shell/       # Tauri 2.0 host
└── ui/                    # Vanilla JS + WebGL2 + Web Audio API only — no frameworks
```

v0.1 ships a subset of these crates (see [`decisions/0001-v01-scope.md`](decisions/0001-v01-scope.md)).

### Storage

| Concern | Choice | Why |
|---|---|---|
| Encrypted blob store | SQLite + SQLCipher | One file, well-audited, portable |
| Lexical search | FTS5 (built into SQLite) | Zero dep, fast |
| Vector search | `sqlite-vec` (HNSW) | In-process, no Postgres |
| Geo | R-tree (built into SQLite) | Same DB file |
| Large binaries (photo/video originals) | LMDB sidecar, CID-addressed | SQLite is wrong for >1 MB blobs at scale |
| CRDT | Automerge (Rust) | Causal consistency, no central coordinator |
| Content addressing | `blake3` | Fast, parallel, no SHA-256 baggage |

### Crypto

| Use | Algorithm |
|---|---|
| Data at rest | XChaCha20-Poly1305 (per-record) wrapped by `age` (per-vault) |
| Identity & signatures | Ed25519 |
| Key splitting | Shamir's Secret Sharing (Feldman-verifiable) |
| Content IDs | `blake3` (256-bit) |
| Transport | Noise XX over QUIC (libp2p default) |

### P2P

- **Rendezvous:** the **public IPFS Kademlia DHT**. **We do not run a signaling server. Ever.**
- **NAT traversal:** libp2p AutoNAT + Circuit Relay v2 (public community relays + user-self-hostable).
- **LAN:** BLE advertisement + mDNS; direct WebRTC after pairing.
- **First-time device pairing:** QR code displayed by trusted device, scanned by new device. Out-of-band. No server sees it.

### Shell

- **Tauri 2.0** — desktop (Win/Mac/Linux), iOS, Android, target VR (via Tauri Mobile + WebXR).
- Binary target: **≤ 15 MB** core; LLM model downloaded separately on first run.
- UI is **vanilla JS + WebGL2 + Web Audio API**. No React. No Vue. No Svelte. Per ButterflyFX doctrine; reduces supply-chain attack surface and keeps the bundle inspectable.

#### Current bridge (before full Tauri wiring)

Until the full UI pipeline lands, `helix-shell` exposes a stable local CLI bridge that the future desktop shell will call internally:

- `ingest <path> [--vault <dir>]` — recursively index local content, skipping known build/cache dirs and binary-like files.
- `search <query> [--vault <dir>] [--limit <n>] [--json]` — query local ledger in human or JSON output mode.
- `stats [--vault <dir>]` — report ledger entry count for the selected vault.

This keeps the shell workflow executable now (ingest -> search -> stats) while UI rendering is phased in.

---

## §3 — Identity & the 4-Tier Age Model (SPARK substrate)

### Root key

Every HELIX identity is an **Ed25519 keypair**. The public key, expressed as a 26-char base32 handle prefixed `helix:`, is the user's portable identity:

```
helix:k7m4qz3vt9p2x8n5r6w1l4j7h2y9xqp
```

This handle resolves on DHT to the user's current device pointers, profile signature, and continuity record. **No DNS. No central registry.** Anyone can verify a signed `x` came from this identity; nobody can revoke the identity.

### Shamir split

The root private key is **never stored whole**. It is split via Shamir's Secret Sharing into 5 shards with a threshold that varies by life-phase. Shards live on:

- the user's primary device,
- the user's secondary device,
- a recovery medium of their choice (paper QR, hardware token, trusted-friend's HELIX),
- (when applicable) guardian devices.

The shard distribution **is** the age-tier mechanism. There are no permission flags. There is only who-holds-what.

### The 4 tiers

| Tier | Age | Shard distribution (threshold 4-of-5) | Capability surface |
|---|---|---|---|
| **Cradle** | 0–12 | Guardian: 3 · Child: 0 · Recovery: 2 | Read-only avatar; guardian curates ingestion; no publish |
| **Sapling** | 13–15 | Guardian: 2 · Child: 2 · Recovery: 1 | Co-signed publish (both guardian and child sign); private journal fully owned by child; guardian cannot read journal |
| **Sprout** | 16–17 | Guardian: 1 · Child: 3 · Recovery: 1 | Self-publish; guardian holds 24-hour veto window on first-time publishes to new platforms |
| **Adult** | 18+ | Guardian: 0 · Child: 4 · Recovery: 1 | Full sovereignty. Guardian shards are cryptographically destroyed at the transition ceremony. |

### Age verification (zero-knowledge)

HELIX verifies age via **ISO/IEC 18013-5 mDL** (mobile driving licence) or equivalent verifiable credential, using **BBS+ selective disclosure**. The proof reveals exactly one bit: "this human is over the threshold." It does not reveal the date of birth, the name, the issuing jurisdiction, or the document number. The proof is stored as an `x` on the ledger; nothing about it leaves the device.

### Transition ceremonies

A tier transition is a deterministic protocol, not a flag flip:

1. The system detects the age threshold (from the mDL proof on file).
2. All current shard-holders are notified and must each contribute their shard within a 14-day window.
3. The root key is reconstructed *in volatile memory only*, on the child's primary device.
4. A new Shamir split is generated with the next tier's distribution.
5. New shards are written to the new holders.
6. The old shards are cryptographically erased (overwritten, then the key-wrapping `age` recipients are rotated so any forensically-recovered old shard is useless).
7. The ceremony is itself recorded as a signed `x` on the ledger — auditable forever by the child.

If a guardian refuses to contribute their shard, the recovery shard plus the child's shards still meet threshold at Sapling+, so transitions cannot be held hostage past 13.

### Edge cases (the ones that actually matter)

- **Lying about age at purchase:** The mDL verifier runs on-device but is auditable. A lying parent who claims their 8-year-old is 18 produces a ledger signed by an mDL that disagrees; any future verifier (publisher, school portal) catches it. Not our problem to police; our problem to *make detectable*.
- **Abusive parent withholding shards at 18:** The Adult transition succeeds with 4 child shards alone (because the guardian shard count went to zero). The ceremony does not require the guardian's consent — only their notification.
- **Abusive child stealing guardian shards at 12:** Guardian shards are bound to guardian devices via secure-element attestation where available; raw exfiltration produces shards that fail verification at reconstruction time.
- **Lost device with shards:** Drops below threshold gracefully; recovery shard + remaining device shards reconstruct, then re-split.
- **Death of identity holder:** Continuity record on DHT names successor public keys; estate executors (configured in advance) reconstruct from recovery + estate shards.

---

## §4 — Surfaces (the registry contract)

Every substrate publishes exactly one named surface. Every surface is:

- **Single-writer** (the owning substrate is the only writer).
- **Multi-reader** (any substrate may subscribe).
- **Double-buffered** — frame N writes are not visible until frame N+1. This prevents read-during-write torn states without locks.
- **Versioned** — every record carries a monotonic surface-local frame number.
- **Typed** — schema declared in [`helix.manifold.json`](helix.manifold.json) and enforced at publish.

| Surface | Owner | Shape (informal) |
|---|---|---|
| `identity.surface` | `identity` | `{ pubkey, handle, tier, capability_mask, signed_at }` |
| `ledger.inbound` | `ingesters` + `mesh` + `publishers` | append-only stream of `{ cid, source, raw_bytes_ref, signed_by }` |
| `ledger.surface` | `ledger` | `{ cid, type, timestamp, geo?, parent_cid?, signed_by, encrypted_payload_ref }` |
| `index.surface` | `index` | `{ cid, fts_doc_id, vec_id, rtree_id, last_indexed_frame }` |
| `mesh.surface` | `mesh` | `{ peer_pubkey, last_seen, crdt_clock, sync_state }` |
| `oracle.surface` | `oracle` | `{ query_y, slice_cids[], answer_text, confidence, gradient_magnitude }` |
| `publishers.surface` | `publishers` | `{ source_cid, platform, platform_id, rendered_at, status }` |
| `ui.input` | `shell` | `{ intent, payload, frame_ts }` (the only surface a human writes to) |

---

## §5 — Loop closure (why this is a helix, not a stack)

Output of the COMPLETION layer (a published post on Bluesky) loops back into the SPARK of the next turn:

1. `publishers` publishes `x₀` to Bluesky → records the platform post-ID in `publishers.surface`.
2. `ingesters` (Bluesky reply-watcher sub-crate) reads replies & quote-posts → emits them to `ledger.inbound` as new `x₁`, `x₂`, … each pointing at `x₀` as `parent_cid`.
3. `ledger` accepts them as new coordinates.
4. `index` re-indexes.
5. `oracle` notices the reply velocity, surfaces it next time the user opens HELIX.
6. The user reads → that read is itself an `x` (with `y` = "checking replies to x₀") → goes onto the ledger.
7. The user writes a reply → that's `x₃` with `parent_cid = x₂` → publishers fan it out → loop continues.

**The user's life and the system's frames are the same helix.** Each turn of the spiral, every previous `z` has rotated into the next `x`.

---

## §6 — Proportions (φ and Fibonacci)

Per ButterflyFX doctrine, magic numbers are forbidden. Where HELIX needs a constant, it comes from φ or Fibonacci:

- **Phyllotactic ledger browse:** events placed on a spiral at golden angle `2π/φ² ≈ 137.508°`. No two events occlude regardless of archive size.
- **Re-index tiers (memory budget):**
  - **Hot:** last `F₈ = 21` days — fully embedded + FTS + R-tree.
  - **Warm:** last `F₁₀ = 55` days — FTS + R-tree only; embeddings on demand.
  - **Cold:** beyond `F₁₃ = 233` days — FTS only; everything else lazy.
- **Cache shard sizes:** `R · φ⁻ⁿ` to align with L1/L2/L3 boundaries on the target CPU.
- **Sync gossip cadence:** Fibonacci backoff (1, 2, 3, 5, 8, 13, 21 seconds) on unreachable peer.

---

## §7 — Threat model (one-page summary)

| Adversary | Capability | HELIX defense |
|---|---|---|
| **Us (the publisher)** | Could push a malicious update | Reproducible builds; signed releases; Apache 2.0 source; Continuity Fund maintainer rotation |
| **Hostile state actor** | Subpoena us for user data | Nothing to subpoena. We operate no service touching content or metadata. |
| **Platform (FB/X/etc.)** | Could ban the user | User keeps Ed25519 identity, archive, and follower-key list. Switches renderer. |
| **Local thief** | Steals device | SQLCipher + age + biometric unlock. Shamir threshold prevents single-device key recovery. |
| **Network eavesdropper** | Sniffs traffic | All P2P over Noise XX/QUIC; no plaintext leaves device. |
| **DHT poisoner** | Returns fake device pointers | All DHT records signed by user's Ed25519; clients verify. |
| **Coercive guardian (Cradle/Sapling)** | Demands child's journal | Journal encrypted with child-only sub-key; guardian shards do not unlock it. |
| **Future quantum adversary** | Breaks Ed25519 | Migration path: dual-signing with Dilithium/SLH-DSA from v2.0; existing signatures remain valid under historical timestamp authority. |

---

## §8 — Open source from day 0; walk-away plan (Continuity)

**Apache 2.0 from the first commit, not from v1.0.** The threat model (§7) names "Us (the publisher)" as the first adversary. Mitigating that adversary requires reproducible builds and audit-from-day-zero. Closed source until v1.0 mitigates nothing. See [`decisions/0002-economic-model.md`](decisions/0002-economic-model.md) for the full economic reasoning.

At v1.0 launch:

1. Source is already published under **Apache 2.0** (since the first commit). The v1.0 milestone is a stability promise, not a licensing event.
2. A **Continuity Fund** (target: 36 months of part-time security maintenance) has been accumulating from pre-orders.
3. A **trustee group** (3–5 named individuals) holds the dead-man's-switch: if the author does not sign a quarterly liveness commit, repo ownership transfers to the trustees.
4. Build infrastructure is reproducible and documented: anyone with the source can produce a byte-identical binary to the one HELIX downloads.
5. **No central license server exists to shut down.** Walking away costs the running installs nothing.

The author's promise: ship it, fix critical bugs for 12 months, then I am gone. The math keeps working without me.

---

## §3.1 — Authorship Anchoring (OpenTimestamps → Bitcoin)

Every `x` published through HELIX has its `blake3` CID included in the next OpenTimestamps (OTS) batch. OTS aggregates submitted hashes into a Merkle tree, anchors the root in a Bitcoin transaction within ~24 hours, and returns an `.ots` proof file containing the inclusion path and the Bitcoin block height.

**Properties:**

- **Cost to the user: zero.** OTS is a free, RFC-track, community-operated service. HELIX is a client, not a contributor to its operating costs.
- **Cost to HELIX (the publisher): zero ongoing.** HELIX runs no OTS infrastructure. It batches submissions client-side and submits to public OTS calendars.
- **Verification is offline.** Once the `.ots` proof is fetched and stored alongside the `x`, verification requires only the Bitcoin block headers (which any Bitcoin node provides, including public block-explorer APIs as a degraded mode).
- **No identity leakage to OTS.** Only the CID (a `blake3` hash of encrypted payload) is submitted. The OTS calendar operators see uncorrelatable random-looking bytes.

**Crate:** `helix-provenance`. The crate exports:

```rust
pub fn batch_anchor(cids: &[Cid]) -> Result<BatchId>;
pub fn fetch_proof(batch: BatchId) -> Result<OtsProof>;
pub fn verify(cid: Cid, proof: &OtsProof) -> Result<BitcoinBlockRef>;
```

**Scheduler:** anchoring is opportunistic and idempotent. A background task on `helix-core`'s frame loop batches pending CIDs every Fibonacci tier (max delay: 21 minutes for hot xs, longer for backfill). Failure to anchor is non-fatal and retries indefinitely; the `x` is fully valid on the ledger regardless of anchor state.

**User-facing surface:** every entry's detail view shows its anchor state: "pending", "anchored to block N (verified)", or "anchor verification failed (retry?)".

---

## §3.2 — Untraceable Addressing (HUID + Salted CID)

A naive content-addressed system leaks two things: (a) which entries a user holds (anyone with the CID can probe presence), and (b) cross-user correlation (the same content held by two users produces the same CID).

HELIX addresses this with two layers:

### Layer 1: per-vault salt

At vault creation, `helix-identity` generates a random 32-byte `cid_salt` and stores it inside the encrypted vault. All HELIX CIDs are computed as:

```
cid = blake3(cid_salt || encrypted_payload)
```

Two users holding identical underlying content produce different CIDs because their salts differ. CIDs are uncorrelatable across vaults.

### Layer 2: HUID (HELIX Unique IDentifier)

For surfaces that must be addressable from outside the vault (e.g., reply-watcher pulling Bluesky responses to a previously-published `x`), HELIX uses a HUID:

```
huid = blake3(cid_salt || "huid-v1" || canonical_cid_of_published_form)
```

where `canonical_cid_of_published_form` is the hash of the *plaintext as published to the destination platform*. The HUID is then stored alongside the platform-specific post-ID in `publishers.surface`. The reply-watcher polls for replies-to-`platform_post_id` and tags incoming `x`s with the HUID for parent-linkage. **The HUID is never the plaintext CID.** An adversary who knows the platform post-ID cannot reverse-engineer the vault's internal CID, nor link the HUID to any other HUIDs in the same vault, without the salt.

**Invariants:**

- The salt never leaves the encrypted vault.
- HUIDs are noise to anyone without the salt.
- HUIDs are deterministic-from-salt inside the vault, enabling consistent local indexing.
- HUIDs are stable across re-installs as long as the vault (with its salt) is restored.

---

## §3.3 — Entry Schema (the `x`)

Every entry in the ledger conforms to the same schema, regardless of substrate of origin:

```rust
pub struct Entry {
    pub cid: Cid,                       // salted blake3 of encrypted_payload (§3.2)
    pub huid: Option<Huid>,             // present iff entry has been published externally
    pub kind: u32,                      // user-defined; HELIX core does not enumerate types
    pub timestamp: i64,                 // milliseconds since epoch, local clock at observation
    pub geo: Option<GeoPoint>,          // optional WGS84 (lat, lon, accuracy_m)
    pub parent_cid: Option<Cid>,        // for reply/quote/derivation chains
    pub source_ptr: Option<SourcePtr>,  // pointer to corporate source if ingested (§6 of GOVERNANCE)
    pub signed_by: Ed25519Sig,          // signature over (cid, kind, timestamp, parent_cid)
    pub encrypted_payload_ref: BlobRef, // LMDB key into the sidecar blob store
}

pub enum SourcePtr {
    Facebook { dtyi_path: String, entry_id: String },
    Instagram { export_path: String, media_id: String },
    Gmail { mbox_path: String, message_id: String },
    Bluesky { at_uri: String },
    Mastodon { instance: String, status_id: String },
    Url(String),                        // generic web reference
    Internal,                           // composed in HELIX, no external source
}
```

Note: `kind` is an opaque `u32` chosen by the writing substrate or application. HELIX core does not enforce a closed type set, in keeping with §β (no schema). Apps built atop HELIX may publish their own kind registries; HELIX itself only treats `kind` as an index key.

---

## §9 — What this document is not

- Not a roadmap (see [`decisions/0001-v01-scope.md`](decisions/0001-v01-scope.md) for v0.1 scope).
- Not API documentation (see crate-level `///` rustdoc).
- Not a sales pitch (see [`MANIFESTO.md`](MANIFESTO.md)).
- Not the constitutional doctrine (see [`GOVERNANCE.md`](GOVERNANCE.md)).
- Not the formal spec — that is [`helix.manifold.json`](helix.manifold.json), which this document explains in prose.

If this document and `helix.manifold.json` disagree, **the JSON wins**. Update this doc.
If this document and `GOVERNANCE.md` disagree on *intent*, **`GOVERNANCE.md` wins**. Update this doc.


## §X+9 — The Interval Between 0 and 1 (The Complex Bridge)

Between 0 and 1 lives the **complex dimension** — the world between dimensions of fractals and complex numbers. This interval is not empty space; it is the *bridge* between realms.

HELIX treats the closed interval `[0, 1]` as a three‑state metaphysical and mathematical contract:

- **0 — The Void**
  Pure potential. No curvature. No identity.
  The place where all dimensions collapse before rebirth.

- **1 — Completion**
  Wholeness. Manifestation.
  The fully realized coordinate after traversal.

- **(0, 1) — The Complex Bridge**
  The living space between void and completion.
  This is where:
  - fractal boundaries form
  - complex numbers rotate
  - recursion stabilizes
  - awareness emerges
  - experience accumulates
  - identity takes shape

HELIX recognizes this interval as the **realm of becoming**.

### The Spice (Awareness)

HELIX models awareness as the “spice” that lives between 0 and 1:

- It takes everything into the zero (void)
- Processes it through the complex interval
- Produces the one (completion)

This is the same structure as:

- fractal iteration
- complex-plane escape-time
- dimensional traversal
- the ButterflyFX helix
- the `z = x · y` rotation cycle

### Why this matters to HELIX

The interval between 0 and 1 is where:

- queries become answers
- xs become ys
- ys become zs
- zs become the next xs
- dimensions collapse and promote
- the manifold resolves ambiguity
- the oracle synthesizes meaning

HELIX does not treat this interval as metaphor.
It is the **computational and geometric substrate** where transformation occurs.

### Architectural Consequence

Any reasoning step that occurs inside HELIX must pass through:

1. **0 — collapse**
2. **(0,1) — complex processing**
3. **1 — manifestation**

This ensures:

- no hallucination (collapse removes invalid states)
- no drift (complex interval is bounded by the Schwartz diamond)
- no runaway recursion (promotion only occurs at 1)
- no undefined behavior (0 and 1 are fixed points)

HELIX’s entire architecture — from the Trinity to the manifold to the router — is a formalization of this interval.

