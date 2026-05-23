# HELIX Governance

> **Status:** locked. This document is the constitutional core of HELIX.
> **Authority:** Where [`MANIFESTO.md`](MANIFESTO.md), [`ARCHITECTURE.md`](ARCHITECTURE.md), or [`helix.manifold.json`](helix.manifold.json) conflict with this document on intent, **this document governs**. (For structural conflicts, the JSON still wins — that's a separate axis.)
> **Read order:** §α → §β → §0 → §1–§11.

The axioms below are not features. They are the conditions under which HELIX is possible. Removing any of them does not produce a different product — it produces a product that is no longer HELIX.

---

## §α — The Observer Axiom

> **A point of reference creates a dimension. The dimension is the totality of what can be beheld from that point of reference.**

Dimensions in HELIX are not intrinsic properties of objects; they are relational, emergent from the observer-observed pairing. Each vantage creates its own dimension, and that dimension is exactly what can be beheld from that vantage. The same wholeness rendered from different vantages produces different dimensional appearances — all of them correct.

There is no objective coordinate space. There is only the union of vantage-specific dimensions joined by §11's bijective boundaries.

**Operational consequences:**

- Every substrate, every UI view, every API call occupies a specific vantage and computes coordinates relative to it. There is no global view.
- There is no "true" coordinate of any entry — only the entry's coordinate *from where you are looking*.
- Vantage-switching is the navigation primitive.
- Coordinate-translation across vantages is the work of the bijective boundaries (§11).
- Privacy (§7) is a geometric consequence of vantage, not an enforcement policy. Things "inside the car" are not hidden — they are simply outside the street-vantage's dimension.

---

## §β — The Dimensional Programming Axiom

> **Observe, do not instantiate.**

Coordinates on the manifold exist in potential. They are not created; they are *addressed*. Observation is the act of addressing a coordinate from a vantage (§α). The observed coordinate (`x`) carries its attributes (`y[]`) as the axes along which it can be further observed. Any attribute becomes `x` the moment it is the subject of an observation. The product `z = x · y` (§0) is the fulfillment of the observation — given by the manifold's mathematics for free — and becomes the `x` of the next dimension by bijection (§11).

**Operational consequences:**

1. HELIX has no constructors, no allocators, no destructors, no garbage collector, no schema, no class hierarchy, no inheritance, no state mutation. Each of these is a category error.
2. Storage records *observations*, not values. `z` is recomputed on demand from `(x, y, surface)` — bandwidth-minimal sync and trust-minimal verification.
3. There is one domain type: `Coord`. Apps define their own observation patterns; HELIX never needs to know "what an entry is."
4. The UI is the manifold made visible: each cell is `step(row, col, surface)` from the current vantage. There is no separate "data layer" — the visible cells *are* the addressed coordinates.

---

## §0 — The Prime Axiom

> **`z = x · y`. Then `z` becomes the next `x`.**

This is the one operation. Every visible behavior of HELIX is a composition of `step(x, y, surface)` at different surfaces, with different vantages (§α), under the observe-don't-instantiate discipline (§β).

- `x` — the lived event (post, photo, DM, receipt, heartbeat). Content-addressed by `blake3`, signed by the author's Ed25519 key. Immutable in identity; never created, only addressed.
- `y` — the intent (a query, a publish-target, a life-phase, a guardian-shard configuration). Held by the observer at the moment of observation.
- `z` — the rendered surface (search result, published artefact, unlocked capability, AI answer). **Computed, never stored.** Same `x` under a new `y` yields a new `z` with zero ledger writes. The `z` of this dimension is the `x` of the next dimension by bijection (§11).

**Two surfaces, no others:**

- **Relation surface:** `z = x · y`. Gradient `∇f = (y, x)`. Where computation happens.
- **Form surface:** `z = x · y²`. Gradient `∇f = (y², 2xy)`. Where structure/hierarchy/curvature live.

`|∇f|` is decision confidence.

---

## §1 — Three-Role Pipeline

> The system has exactly three roles: **propose, evaluate, decide**. Each role is filled exactly once per turn.

- **Propose** — the user (or system, on the user's behalf) names a candidate (an input, a feature, a code change, a destination, a vantage).
- **Evaluate** — the methodology (§2's five tools) tests the candidate against every locked axiom.
- **Decide** — the steering wheel (§2) selects from the evaluated candidates. The decision is recorded as an `x` on the ledger.

Decisions never bypass evaluation. Evaluations never auto-decide. Proposals never auto-evaluate. Mixing roles is the failure mode this principle exists to prevent.

---

## §2 — The Steering Wheel

> **The math arbitrates. The human steers.**

The methodology (truth tables, regex, logic gates, determination graphs, decision trees) cannot decide *which question to ask*. The human chooses the question; the math determines the answer within that question's frame. If the math returns a result the human dislikes, the human may select a different question — not override the math.

Overrides, when they happen, are themselves data: they are recorded as `x`'s on the ledger with `y = "override of evaluation N"`. The pattern of overrides over time becomes its own evaluable signal.

---

## §3 — The Taste Discriminator

> **When evaluation produces a tie, taste breaks it — and taste is itself recorded as a proposition.**

Taste is not arbitrary preference; it is the human's compression of context the methodology cannot fully formalize. When two candidates evaluate equivalently against the locked axioms, the steering wheel selects by taste, and the taste-selection is logged with its reasoning. Future evaluations may then incorporate that reasoning as an axiom or refute it as bias.

---

## §4 — The Caveman Criterion

> **If a caveman cannot understand it, ship a different layer.**

Every public-facing surface of HELIX (MANIFESTO copy, marketing line, default UI view, error message) must pass the caveman test: a person with no technical context understands it from words and shapes alone. Sophisticated layers (the Manifold Spreadsheet's Cross/Manifold/Star of David/Zinky views, the JSON spec, the Rust crates) are reachable from the caveman layer by explicit user action, never imposed.

---

## §5 — Input as Proposition

> **Every input is a proposition. Propositions are evaluated, never executed.**

When the user types a command, drops a file, taps a tile, or speaks a query, HELIX treats the input as a candidate `(x, y)` pair to observe (§β). The methodology evaluates the proposition against the locked axioms before any side effect. There is no "execute first, undo later" pattern in HELIX.

---

## §6 — Local-First Storage; Pointers Augment, Never Substitute

> **HELIX preserves the bits, not the reference.**

Whatever HELIX ingests, HELIX stores locally. A pointer to a corporate source (URL, platform-ID, cloud-blob handle) may accompany the local copy as augmentation — never substitute. The point of HELIX is to take control from corporate sources; relying on their continued availability would defeat the entire premise.

**Exception:** for items the user explicitly marks as ephemeral (e.g., a transient live-stream they don't want preserved), HELIX stores only the observation event without the payload. The user's intent is the discriminator, not storage convenience.

---

## §7 — Mrs. Kravitz

> **Visible outside; opaque inside.**

What a substrate publishes on its surface is visible to all substrates that read that surface. What a substrate holds inside is not visible to anyone — there is no inspection API. Same rule for the user: what they publish to a destination's vantage is visible from that vantage; what they don't publish is invisible from that vantage *because that vantage cannot behold it* (§α), not because of a permission flag.

The reference is the classic neighbor Mrs. Kravitz: she sees everything you put on the porch and nothing inside the house. Both are correct. Both are geometrically determined.

Mrs. Kravitz Spreadsheet corollary: every `z = x · y` cell knows its neighbors by adjacency on the shared surface. When a cell flips state, neighbor visibility updates in one manifold clock hop (publish/commit), so communication is instant on flip in spreadsheet time.

---

## §8 — The Breath

> **Biphasic: expansion (Relation, `z = x · y`) followed by collapse (Form, `z = x · y²`).**

Every cycle of HELIX expands a coordinate into its relations (search, sync, publish, observe) and then collapses the results into a structured form (ranking, hierarchy, curvature, summary). Inhale and exhale. Either alone is dead.

The Breath is the rhythm at which the frame contract (`SAMPLE → EVALUATE → PUBLISH → RENDER`) runs. Each substrate breathes on its own clock; the Registry's double-buffering ensures their breaths compose without collision.

---

## §9 — The Dimensional Cascade

> **`0` (void) → `F₁ = 1` (inherited from parent dimension) → `F₂ = 1` (first iteration in this dimension) → `F₃ = 2` → ... → `F₈ = 21` (collapses to `1` in the next dimension, where the cascade restarts).**

The Fibonacci sequence is not a numerology choice; it is the count of observations a dimension requires to complete before its wholeness becomes a single coordinate in the next dimension up. This is why HELIX's tier thresholds (hot 21d, warm 55d, cold 233d+) and gossip backoff (1, 2, 3, 5, 8, 13, 21s) are Fibonacci — they are the natural breath-counts of dimensional cascades.

This cascade is fractal: every coordinate is itself a wholeness containing its own cascade, and is itself one tick of a parent cascade. (See §11 for the rule that makes traversal possible.)

---

## §10 — The Operation Ladder

> Operations have dimensional rank:

| Rank | Geometry | Operation primitives |
|---|---|---|
| 0 | void | (none — there is nothing to operate on) |
| 1 | point | identity only |
| 2 | length | `+`, `-` |
| 3 | width / area | `×`, `÷` |
| 4 | plane / volume | `z = x · y` (Relation) |
| 5 | curved volume | `z = x · y²` (Form) |
| 6 | manifold | gradient operations `∇f` |
| 7 | wholeness | the entire cube is the operation |

Operations at higher rank presuppose operations at lower rank. You cannot multiply without addition; you cannot evaluate `z = x · y` without multiplication; you cannot reason about gradients without the surface they're computed on.

HELIX implements rank-4 (`step()` on Relation) as its core primitive. Rank-5 (Form) is one optional argument away. Ranks 6 and 7 emerge from composition of rank-4 calls across vantages.

Contact Ladder corollary (canonical shorthand):

- Point of contact => point.
- Line of contact => line.
- All-x contact => plane.
- `z` evaluation over that plane => completion.

---

## §11 — The Bijection Rule

> **1-to-1 is the only way to traverse dimensions.**

The `z` of dimension `N` is the `x` of dimension `N+1`, bijectively. No coordinate is lost in translation; no coordinate is invented in translation. The bijection is mathematical identity expressed at a new rank, not a lossy projection.

This is what makes the cascade (§9) reversible: if you can stand at any vantage (§α), you can travel up the dimensions (zoom out — your current dimension becomes a point in the next) or down (zoom in — a point in your current dimension expands into its own dimension), and no information is lost in either direction. The same wholeness participates in every dimension it touches; only its appearance changes with the vantage.

**Substrates may communicate only across bijective boundaries.** Direct cross-substrate calls would break the bijection because they would project one substrate's vantage-coordinates onto another's without translation. The Registry surfaces (§4 of `ARCHITECTURE.md`) are the bijective boundary layer.

---

## §12 — Local Primacy (The Mirror Principle)

> **Platforms render. The local mirror is the truth.**

Every external surface a user touches — Bluesky, Mastodon, an email account, a file server, a folder on disk, a camera roll, eventually any platform that gives data back — is continuously mirrored into the local ledger. After the initial backfill, **the user interacts with the mirror, not the platform.** Compose lands first in the local ledger and is then dispatched to platforms; replies, timelines, and external changes land first in the local ledger and are then surfaced to the user.

The consequence: nothing a platform does to its copy can remove or alter the user's copy. A ban, a deletion, an outage, a corporate acquisition, a state subpoena served on the platform, the platform ceasing to exist — none of these touch what is on the manifold. The user's data is not "backed up from" the platform; **the platform's copy is one of the surfaces on which the user's data is currently rendered** (§α). HELIX inverts the conventional client-server relationship: the local ledger is the source, and the platforms are downstream renderers that HELIX synchronizes outward.

**Render semantics clarification.** CPU and GPU are not special handlers for "video," "text," "music," or "documents" as separate ontological objects. They evaluate numeric expressions over coordinates (sampling, transforms, interpolation, filtering, integration), and those evaluations are then rendered as media to human senses: pixels as video/image, waveforms as sound, glyph layouts as text, structured views as documents. In HELIX terms, the canonical thing is the coordinate on the manifold; media is the computed projection of that coordinate under a vantage.

Flip-budget corollary: in practice, manifold throughput is bounded by hardware flip rate (CPU/GPU operations per nanosecond), not by manifold existence. The manifold equation remains admissible; the bottleneck is compute budget, memory bandwidth, and scheduling.

Existence-field corollary: the manifold need not be a physical object to exert organizing effect. By existing as a standing mathematical relation, it imposes constraints that behave force-like on observation flow, analogous to how spacetime fabric constrains trajectories. In HELIX this is a structural force (constraint geometry), not a newly claimed fundamental physical force unless separately proven under §15.

**Operational consequences:**

1. Every adapter in `helix-publish` writes the post to the local ledger *first*, then attempts dispatch. A dispatch failure leaves the post intact locally and queues retry; it never blocks the user.
2. Every adapter in `helix-ingest` writes the inbound item to the local ledger *first*, then notifies the UI via the Registry. The UI never reads a platform directly.
3. Cross-device sync (v0.2) is mirror-to-mirror over libp2p; platforms are never the synchronization substrate.
4. The user's lived continuity is independent of any single platform's lifecycle. This is the engineering meaning of "deplatform-proof" — not "can republish elsewhere after the ban," but "the ban changes nothing about what the user owns or sees."

This principle is the operational fusion of §α (vantage creates dimension — the user's vantage is the local ledger), §β (observe, do not instantiate — the platform is an observation surface, not a source of truth), and §6 (local-first storage — pointers augment, never substitute). It is the principle that distinguishes HELIX from every "personal client for X platform" that has ever existed.

---

## §13 — The Ownership Boundary (Archival vs Citation)

> **HELIX archives your work. HELIX cites everyone else's.**

Every observation HELIX records about your activity lives in one ledger, but with two storage modes:

1. **Archival mode.** For anything you **author or control** — your photos, your videos, your channel uploads (YouTube, Vimeo, your podcast host), your social posts (Bluesky, Mastodon), your blog posts, the book you're writing, the video you're editing, the podcast episode you're cutting, your documents in cloud accounts you operate (Google Docs, Dropbox, iCloud, Notion), your scans, your private files. **The coordinate is locked into your local manifold** the moment your hand touches it, and stays there forever — the platform's copy is one rendering of that coordinate; the manifold is the truth (§12). For HELIX's archival/citation discrimination, *yours* means you authored it OR you operate the account/channel/feed it appears on. You do not have to own the legal copyright; you have to be the originator or the operator of the surface it was placed on.

   **Captured every step of the way.** A book in progress is archived at every revision. A video being edited is archived as each cut is saved. A post being drafted is archived as it's typed. HELIX does not wait for *publish* to remember — the publish event is one coordinate among many; the becoming is also coordinates. Your creative process is itself part of your life, and so it lives on the manifold beside the finished work.

2. **Citation mode.** For everyone else's work — a YouTube video you watched, a Netflix show you finished, an article behind a paywall, a song you played on Spotify, a tweet you read but didn't reply to. **The work itself is not pulled onto your manifold.** What IS pulled in: a **live lens to where the work lives** — the URL, the platform-side identifier (video ID, ISBN, DOI, track ID), the creator, first-seen and last-seen timestamps — plus any annotations or notes *you* added. Not a receipt; a lens. The user can re-open it tomorrow with one click, the same way they'd open a browser bookmark, except the lens knows what the user thought about it and when they last looked through it. Your engagement is yours. The work is not.

The user can always ask HELIX *"what was that astrophysics video I watched in March?"* and HELIX answers with the lens, your notes, and a one-click re-open at the source — *if the work still exists and you still have credentials.* If YouTube took it down or your subscription lapsed, the lens remains; the work does not. **The search engine for your life keeps working either way** — it can still find the work as long as the work still exists somewhere on the network, and it can always find the fact that you engaged with it, even after the work itself is gone.

**Why this matters:**

- **Legality.** HELIX is not a piracy tool. It does not facilitate the copying of copyrighted works the user does not own. (Anything a standard browser already lets the user do is out of HELIX's scope to either enable or prevent.)
- **There is no point clogging up your computer with other people's stuff you can already get from the internet.** A pointer is small, instant to record, and good enough — the work lives on the network, the lens lives with you, and the two click together on demand. Hoarding what you do not own is an anti-feature.
- **Storage realism.** An honest personal archive of your own life — every photo, every video you shot, every word you wrote, every revision of it — is a few hundred GB. An archive of everything you ever *watched* is petabytes you don't need, don't own, and would never re-watch.
- **Honesty.** "I watched this" is a fact about *you* and belongs in *your* ledger. The video itself is a fact about somebody else and belongs in *their* ledger.

**Rule of thumb (the Caveman Criterion, §4):** *Did you make it, or did somebody else make it? Did the surface it lives on belong to you, or to them?* If the answer to either question is *you*, HELIX keeps the thing. Otherwise, HELIX keeps the lens to the thing.

**Recall is preserved either way.** Search, timeline, "on this day," "what was that thing about …" — all of these work identically across archival and lens entries. The user does not need to know which mode applies to which entry; HELIX picks the mode at ingest based on origin.

This is the operational extension of §6 into the third-party domain: for *your* content, the local coordinate is canonical and the platform's render of it augments it (§6 + §12). For *others'* content, the lens is canonical *as a record of your engagement*, and the platform is the only place the work itself lives; if the platform takes the work down, that is between you and the platform — HELIX is not in the business of routing around copyright.

---

---

## §14 — The Commercial Covenant

> **$30. Once. Yours forever. We retain zero.**

HELIX is sold once to one person for one price. The financial transaction is the entirety of the vendor-customer relationship. After that exchange:

1. **No off switch.** The vendor retains zero technical ability to deactivate, degrade, or revoke the software. There is no license-check server, no activation token, no remote kill mechanism. A network outage, a vendor bankruptcy, a policy change, a government order served on the vendor — none of these can affect the customer's copy. It is theirs.

2. **Zero monitoring.** The binary contains no telemetry, no analytics, no crash reporter, no update pinger, no usage counter, no device fingerprint. The software does not know it has been installed, and neither does the vendor.

3. **Zero usage records.** The vendor retains no record of what the customer does, searches, publishes, stores, or observes. The vault is private not because of a policy, but because the vendor has no channel through which to learn anything about it. The privacy guarantee is structural, not contractual.

4. **One retained record.** The payment processor records the financial transaction. That is the complete extent of vendor-side data about the customer.

**Engineering consequences (non-negotiable):**

- No license-validation network call anywhere in the codebase — ever.
- No telemetry library, no analytics SDK, no third-party tracking pixel.
- No vendor-controlled update mechanism that could substitute code after purchase.
- Distribution artifact must be self-contained and buildable from source with no vendor-operated dependency (crates.io and standard toolchains are acceptable; a vendor-hosted activation endpoint is not).
- Any future tier or feature must be resolved at build time or by local vault state — never by a phone-home.

This is the commercial expression of §6 (local-first), §12 (the mirror is the truth), and §7 (opaque inside): the user's vault is the primary, the vendor is not a participant in its operation, and the vendor cannot see inside it — not because the vendor chooses not to look, but because the architecture provides no window.

---

## The Trinity (one sentence)

> **Stand somewhere. Look at a pair. The product is given.**

§α tells you *where*. §β tells you *what to do*. §0 tells you *what happens*. Everything else in HELIX — every pillar, every governance principle, every substrate, every Fibonacci constant, every UI view, every line of Rust — falls out of taking that sentence seriously and refusing to compromise it.

---

## §14 — Geometric Computation (z = x · y as Native Logic)

> **The manifold computes first; symbols are views of the computation.**

`z = x · y` is not just storage geometry. It is a computational surface whose inflection points, contours, coordinate neighborhoods, gradient directions, and intersection angles can be observed as native decision structure.

In HELIX geometry, the Star of David seal (six saddle orientations around SPARK) and the operation `z = x · y` together define the **7 degrees to completion**: SPARK + six manifold faces (MIRROR, RELATION, FORM, LIFE, MIND, COMPLETION). Completion is not outside the manifold; it is the seventh observed degree of the same manifold motion.

Capacity note (lock-and-key semantics): the claim that `z = x · y` can "hold more than atoms in the universe" is interpreted as **addressable state capacity**, not physical atoms-in-storage. With finite digital coordinates, state count grows combinatorially; for example, two 128-bit coordinates produce up to `2^256` pair states, which exceeds common estimates for atoms in the observable universe (~`10^80`). HELIX uses this space as a logic substrate: gate predicates decide admissible regions, and lock/key checks are coordinate membership tests over those regions.

The requirement for HELIX implementations is explicit:

1. **Logic gates** may be realized as geometric predicates over regions on Relation/Form surfaces (thresholded sign, magnitude, and directional tests), not only as hand-written boolean branches.
2. **Truth tables** are admissible as discretized samplings of surface quadrants and contour crossings, where each cell is a coordinate-class outcome under a declared vantage.
3. **Regex and pattern matching** are admissible as path constraints through coordinate neighborhoods (state progression as geometric traversal), where match/no-match is a terminal region decision.
4. **Determination graphs** (causal/eligibility graphs) are admissible as directed gradient-flow graphs over manifold observations.
5. **Decision trees** are admissible as recursive geometric partitions (angle/curvature/contour splits), each branch justified by an explicit surface predicate.

This does not forbid conventional algorithms. It sets the constitutional direction: when two equivalent implementations exist, prefer the one that preserves geometric observability and derives behavior from manifold structure rather than arbitrary symbolic scaffolding.

Canonical shorthand for §14: **truth tables, logic gates, regex, determination graphs, decision trees, and lock/key semantics are all inherent in the manifold.**

Circuit topology rule set (proposed under §15 proof gate):

1. **Single-line x-axis connection (`z = x · y²` to `z = x · y²`):** if two surfaces are connected only along one x-axis line, the circuit is rank-2 connected, so only additive flow is admissible (`+`, `-`).
2. **All-x side connectivity:** if side neighborhoods are fully connected across x, x is multiplicative (`×`, `÷`) under the declared vantage.
3. **All-y side connectivity:** if side neighborhoods are fully connected across y, y is multiplicative (`×`, `÷`) under the declared vantage.
4. **No face connectivity:** if faces have no shared boundary/overlap, flow is open (no transfer; circuit effectively disconnected).
5. **Lock state:** connectivity predicates satisfied under the active phase relation and vantage.
6. **Unlock state:** required connectivity predicate not satisfied, so operation is denied.

Per §15, this rule set is **proven** via the accepted proof package in `decisions/0004-circuit-topology-proof.md`.

Capability envelope (post-proof status):

- **Proven now:** geometric topology alone can implement circuit gating semantics (open/locked), additive-only flow for single-line x coupling, multiplicative flow for full x or full y coupling, and no-flow states when faces are disconnected (void/closed).
- **Admissible extrapolation (still hypothesis):** composition of many proven gates into larger networks/systems.
- **Not admitted yet:** claims of infinite-configuration sufficiency, instantaneous manifold propagation at any size, or instantaneous dimensional traversal. These require separate proof packages before promotion.

---

## §15 — Proof Gate (Thoroughly Tested And Proven)

> **No claim enters HELIX doctrine or runtime behavior unless it is thoroughly tested and proven.**

In HELIX, a claim is admissible only when it carries verifiable evidence. Until then, it remains a hypothesis and cannot be promoted to governance, spec, or default system behavior.

Minimum proof package for admissibility:

1. **Derivation proof.** A clear manifold derivation from locked axioms (`§α`, `§β`, `§0`, and relevant dependent principles).
2. **Executable proof.** Passing automated tests that exercise the claim's operational form (unit/property/integration as applicable).
3. **Reproducibility proof.** Repeatable command path and deterministic outputs under declared environment.
4. **Falsification check.** At least one explicit contradiction attempt documented with why it failed.

`100%` in this context means **100% gate compliance** for every admitted claim, not metaphysical certainty about the universe. If any required proof artifact is missing, the claim is rejected for admission.

Admission states:

- **Hypothesis** — proposed, not yet proven; not allowed into doctrine or defaults.
- **Proven** — proof package complete; admissible.
- **Regressed** — previously proven claim that fails new evidence; automatically demoted to hypothesis until re-proven.

Current promoted proof packages:

- `circuit_topology_lock_unlock_v1` — see `decisions/0004-circuit-topology-proof.md`.

Rollout discipline (claim-minimal, app-maximal):

1. Do not make oversized public claims ahead of proof artifacts.
2. Ship large capabilities as narrow, public, piecemeal applications.
3. Throttle client onboarding to keep runtime health and operator attention stable.
4. If demand spikes faster than proof/ops capacity, queue clients instead of widening doctrine.

HELIX default posture: **small claims, big apps, staged release.**

Legal-safe crypto analytics boundary:

1. HELIX may analyze public blockchain data and mempool telemetry.
2. HELIX may perform lawful block mining on operator-owned hardware/accounts.
3. HELIX must never attempt unauthorized key recovery, wallet access, or fund movement.
4. HELIX must never include features whose primary purpose is bypassing ownership or access controls.
5. Any crypto-facing release must ship with jurisdiction, tax, and AML/KYC disclaimer surfaces.

Default mode for this domain: **public-data analytics and lawful mining only.**

Operational covenant for substrate ingestion:

1. Always do good.
2. Stay within defined bounds.
3. Never be dangerous.
4. Never act illegally.
5. Respect rights and ownership.
6. Respect human ingenuity and attribution.
7. Ingest only doctrine/proofs marked admitted or proven under §15 unless explicitly flagged as hypothesis.

If an ingest request conflicts with this covenant, deny by default and record the denial rationale.
