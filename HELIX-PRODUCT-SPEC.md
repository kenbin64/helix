# HELIX Product Spec (consolidated)

### Make your computer useful again, not a labyrinth of disjointed items.

*Working consolidation as of 2026-06-18, status re-verified 2026-10-18. Subordinate to the canonical docs: GOVERNANCE.md governs intent, helix.manifold.json governs structure. This is prose that gathers the product picture (engine, features, browser) in one place.*

**Proof gate (HELIX's own rule):** a claim is admitted only when thoroughly tested and proven; otherwise it stays a hypothesis. Every capability below is tagged **[Built]** (in code and tested today), **[In progress]**, or **[Vision]** (imagined, labeled, not claimed as fact). The status section reports what the test suite actually confirms.

---

## 1. The one line

Make your computer, and your whole digital life, useful again instead of a labyrinth of disjointed items. One local-first app that finds anything, drills into anything, acts on it, keeps it all related, and leaves it owned by you on your own machine.

## 2. What it is

HELIX, the life search engine you own forever, grown into a workspace and then a browser. Built as a **Tauri** app (the system WebView gives Chromium-class web compatibility) with a **Rust engine** (the HELIX ledger and search) and the **AI trust layer** on top. Local-first, no server, one payment, you own it. **[engine partly Built; workspace In progress; browser Vision]**

## 3. The data model: everything related, nothing duplicated

The principle: make data useful again by keeping its structure and its relationships, never flattening it to dead values (structure over number).

- **Everything is a pointer.** Identity is a handle held as a pointer, never copied; relationships are pointers; each thing points straight at its neighbors (index-free adjacency). **[content-addressing Built; full pointer model Vision]**
- **Dedupe by content.** Identical content is stored once and referenced everywhere. A dedupe function finds duplicate files and collapses them to a single unit plus references. **[content-addressing Built; active file-dedupe Vision]**
- **The dimensional ladder:** point = a cell (one atomic value); line = a column; width = rows; plane = a table; cube = the table stacked over time, deltas and versions (event sourcing); whole object = many parts collapsed into a single point at the next level (encapsulation, "z becomes the next x"); and that point is the building block of the next dimension. Recursive, with relationships as first-class edges. **[Framing; the ledger spine Built]**

## 4. The four verbs

### Find **[partly Built]**
- The whole C: drive open by default: instant filename and path search via the NTFS Master File Table, kept live by the USN journal, with file contents indexed lazily in the background, your own folders first. **[ingest/search CLI Built; C-default + MFT Vision]**
- System and hidden files are alerted and de-ranked, never blocked. If Explorer can show it, it is fair game; the OS enforces the real permissions. **[Vision]**
- One search across your files, your social, your ledger, and your web history. **[files and social Built via CLI; web history Vision, needs the extension]**

### Drill **[partly Built: text parts, byte floor, and media header facts; other lenses Vision]**
- Built and tested (2026-09-15): a document descends into sections, paragraphs or lines with a byte floor (`helix-ledger` `parts.rs`); PNG, JPEG (frame and EXIF) and PDF header facts are read and become groupable lenses (`media_meta.rs`); documents that share a folder, type, host, date or name are linked, so traversal walks from one to its neighbors (`lenses.rs`).
- Any result can be launched or displayed. The one guard: never silently run an executable; reveal or preview, and confirm before running.
- Any object can be drilled through its structure and its metadata, in both directions, down to the byte and bit as the universal atomic floor, via a lens per type (folder, text, JSON and XML, image with EXIF, audio and video, PDF and DOCX, binary). Common lenses first; the byte view always works as the fallback atom. Drilling is lazy and virtualized so huge objects stay instant.

### Act **[partly Built: rename and annotate; undo and the rest Vision]**
- Built and tested (2026-09-15): rename a source file (validates the name, refuses to overwrite, renames on disk before updating the index; **no undo yet**), and annotate with title, description, comments and tags stored in HELIX and indexed, never written into the source. Tags become lenses.
- Rename files. Add and edit metadata two ways: written into the file where the format has a slot (EXIF, ID3, XMP, Office properties), and stored in HELIX's own ledger for anything that cannot hold it, leaving the source untouched. Most people do not know they can shape their own metadata; making it one click is the point.
- Dedupe, and batch rename-with-increment (name_001, name_002, with collisions auto-incremented).
- Every action is a reversible delta in the ledger, so undo and full history come for free. **[Vision: rename does not have undo yet]**
- Other people's work is held as a lens only: annotate in HELIX, never alter the source.

### Organize **[Vision]**
- Index, group, and facet by any axis: type, date, folder, tag, author, size, any metadata that exists. Group-by is just choosing which dimension to organize along.
- Thumbnails, generated lazily and cached, reusing the OS shell's thumbnail providers; common formats first.
- The normal right-click "context" operations surfaced and traversable as first-class nodes, not buried in a menu.

## 4.5 The results table and ButterflyFx storage **[Vision; GEP codec Built on reference lenses]**

Results display as a table that is **pageable and sortable both ways**, with columns: name, type, created date, modified date, **normal bits** (status-quo size), **butterflied bits** (the ButterflyFx capsule size), **saved**, and status (normal or converted). Each file shows both sizes so the user sees the trade with their own eyes.

- **Butterflied bits are measured, not aspirational.** The capsule is the rule plus the residual, what it takes to rebuild the file at runtime instead of storing every byte. For structured, generable content the saving is large; for already-compressed or random files (most JPEGs, MP4s, ZIPs, encrypted blobs) there is little to gain, the capsule falls back to raw, and "saved" reads near zero. The column is literally a per-file measurement of how much geometry a file has; the boundary is the dial.
- **Always lossless and reversible by construction.** Rule plus exact residual rebuilds the original byte for byte, so converting back is guaranteed, not bolted on. At runtime the bytes are reconstructed from the capsule on demand (derive-not-store). The cost: it trades storage for compute, it is not faster.
- **Convert only with explicit consent.** Never silently; show both sizes and the saving first, then a Convert button. The conversion is a reversible delta in the ledger, so any file flips back to normal bytes at any time. Files held only as a lens (other people's work) show the number but the convert action is off.
- **No support for a type means no gain:** a file type ButterflyFx does not yet handle is stored raw and shown as no saving.
- **Measured, not guessed:** the true butterflied size comes from actually running the encoder, so compute it lazily or on demand, or show a clearly labeled estimate, never a fabricated number.

**Reference implementation status [Built + tested, 27/27, re-run 2026-10-18]:** the convert-and-reverse round trip is implemented and tested in `c:\projects\butterflyfx-storage\` (`bfx-convert.js` + `bfx-convert.test.js`, run with `node bfx-convert.test.js`). Proven: lossless and byte-identical on every input including random and empty; real savings only (structured data shrinks, random falls back to raw and is left alone); only-converts-when-it-actually-saves; all-or-nothing reversal (temp file, verify hash, atomic swap; a corrupt capsule is refused with the original left intact and no temp behind); and the space check (refuses with the exact byte shortfall, restores when there is room). This reference uses simple lenses, not the proprietary geometric lenses, so the round-trip **semantics** now wear **[Built]**; swapping in the real lenses and porting it into HELIX's Rust core is still **[In progress]**.

### User-facing copy (the pitch and the consent screen) **[Draft: not to ship until each promise below has a passing test]**

Not yet built or tested: the "No slow files" filter (needs a defined threshold), the multi-drive space check and reserve, the progress bar and resume, and encrypted cloud upload. The round trip, all-or-nothing reversal and single-volume space check are tested in the reference implementation.

**Headline:** Free up disk space with ButterflyFx, safely and reversibly.

**One line:** ButterflyFx stores eligible files as a compact rule plus a small correction and rebuilds them exactly when you open them, so they take less room on disk without losing anything.

**Before you convert:**
- **Estimated savings on this drive: about [X].** It depends on the type of your files and is an estimate; actual savings vary. We scan first and show you the real number for your files before you agree to anything.
- **Only files that actually save are included.** If a file would not get smaller, ButterflyFx leaves it exactly as it is.
- **Nothing is lost and nothing is damaged.** Every conversion is exact and fully reversible; you can restore any file to its original, byte for byte, on demand.
- **Converted files are rebuilt at runtime.** Opening one reconstructs the original from the stored rule. This uses a little extra CPU; the trade is less disk space for a small amount of compute.
- **No slow files.** If reconstructing a file would noticeably slow it down, ButterflyFx does not include it and leaves it running normally.
- **You are in control.** Conversion happens only when you agree, and you can convert any file, or all of them, back at any time.
- **Keep room to reverse.** Restoring a file rebuilds it to full size, so ButterflyFx checks you have enough free space before it converts and before any bulk restore, and it always keeps a safety reserve so a reversal can never get stuck. You can point extra space or backups at an external drive, a thumb drive, or a cloud service. If you use the cloud, keep a local backup too, because no single copy in one place is safe, and ButterflyFx encrypts anything before it is uploaded, so nothing readable ever leaves your machine.

- **A progress bar, and please wait for it.** A restore shows how far along it is, percent complete, and asks you not to turn off your computer until it finishes. If the power does cut out, nothing is harmed: each file is all-or-nothing, so the files already restored stay restored, the ones not yet finished stay safely as capsules, and you simply resume where you left off. Anything not completed is never left expanded.

**The one sentence:** ButterflyFx trades a little CPU for disk space, only on the files where it helps, always reversibly, and never on the files where it would not.

**The space check (hard rule).** Before any restore, ButterflyFx adds up the free space across your whole machine and **every connected drive** (internal, external, and thumb drives) to confirm a full restore will fit. If it will not, it **never starts**, and it tells you exactly how much more you need, for example "connect or free 4.2 GB to fully reverse." You can then plug in a drive, free some space, or restore the files that do fit now and the rest later. **It never begins a reversal it cannot finish; there is no such thing as a half-expanded file.**

**Implementation guards (so the reversible promise always holds):**
- The space check sums all **currently connected** volumes; cloud counts only if it is actually synced and available locally, otherwise it is treated as backup, not as reversal headroom. A free-space **reserve** is always kept, so a drive is never filled to the brim.
- Reversal of any single file is **atomic, all-or-nothing, never partial.** A file is either fully restored and verified or left untouched as its capsule; it is never left half-written or damaged. The mechanism is the standard safe one: restore into a temporary file, verify it is byte-identical to the original (hash match), atomically swap it into place, and only then release the capsule. A power loss, crash, or out-of-space mid-restore leaves the original capsule intact and discards the temp, so no file is ever corrupted. (A batch "restore all" can be partial *across files*, doing the ones that fit and leaving the rest as capsules, but no individual file is ever partially reversed.)
- Reversal can **target any connected volume** with room, so a full internal drive does not block you if an external drive has space.
- Day to day, reversal is on demand, so you only ever expand the one file you open; the full-set space math only matters for a "restore all."
- Cloud is optional and encrypted before upload, consistent with the local-first, nothing-readable-leaves pillar, and a local backup is always recommended (the standard keep-more-than-one-copy rule).

## 5. Publish and own (the HELIX core) **[partly Built]**
- Publish once to many platforms; mirror replies and timelines into your own encrypted, content-addressed ledger; keep a lens, not a copy, for other people's work. **[Bluesky loop Built; Mastodon adapter In progress (code exists, tests cover input checks only, no live publish test); more platforms Vision]**

## 6. The browser layer **[Vision]**
- The Tauri shell grows into a browser: Chromium-class rendering from the system WebView, the HELIX engine underneath, the trust layer giving grounded, cited, measured AI, and a geometry-aware cache and transport (GEP) for generable content. Dimensional drilling up and down through hyperlinks. Not a Chromium fork from scratch.

## 7. Architecture **[core partly Built]**
- Tauri (Rust plus system WebView) | HELIX engine (ingest, ledger, search, crypto, sync, identity) | the lens registry (drill and reconstruction) | the trust layer (grounded AI). The Rust workspace exists; the browser is vision. Two front ends exist today: `helix-gui`, the Tauri 2 host (in progress), and `helix-serve` (a binary in `helix-shell`), a local server for a Windows-style file explorer UI (built 2026-09-15). Which one ships as the product is still to decide.

## 8. The boundaries (kept in front, per the proof gate)

- It is **not faster.** Derive-not-store trades compute for storage and bandwidth.
- **No magic compression.** The win equals the structure present; genuinely random data costs its full size.
- **Image enhancement invents plausible detail;** it does not recover detail that was never captured. Lossless reconstruction (rule plus residual) is a separate, exact thing and is labeled separately.
- **Secrets and passwords are never derived.** They are high-entropy and incompressible; encrypt and store them, use vetted standards (passkeys, WebAuthn, the OS keychain, audited vault libraries), and never write your own cryptography.
- **C: by default and the MFT need admin elevation** (a one-time prompt; otherwise fall back to the Windows Search index or a slower walk). The index maps the whole drive, so it stays encrypted and local.
- **"Nothing sensitive leaves" requires local AI,** which needs capable hardware; any cross-device sync must be end-to-end encrypted.

## 9. Status: what is proven today (verified 2026-10-18)

**2026-10-18 re-run:** `cargo test --workspace` passes, **156 tests passed, 0 failed** (up from 65; the growth is mostly `helix-ledger`, now 47, covering lenses, parts, media facts, rename and annotate). Two compiler warnings (an unused variable and an unused import), no failures. `node bfx-convert.test.js` in `butterflyfx-storage`: 27 passed, 0 failed. The CLI quickstart and the `helix-serve` UI were not re-run by hand on this date.

Since 2026-06-18, built and tested: drill into text parts with a byte floor, media header facts, shared-lens traversal, rename (no undo), annotate, and the `helix-serve` file explorer UI. Still not built: C: drive MFT search, dedupe, convert in the Rust core, the multi-drive space check, undo.

The 2026-06-18 record, kept for history. `cargo test --workspace` and the CLI quickstart were run on 2026-06-18:

- The workspace compiles clean and the suite is **green: 65 tests passed, 0 failed** across the core crates (helix-core, helix-eval, helix-identity, helix-ledger, helix-ingest, and others). (An earlier note of "2 tests" was a truncated-output error and is corrected here.)
- The **core CLI works end to end,** verified by hand: `ingest README.md` ingested the entry; `search manifold` returned real hits with content-addressed CIDs and snippets; `stats` reported the entry count. Search activity is itself logged to the ledger.
- Coverage is solid for the core crates but **not uniform:** some crates (shell, gui, api) have no unit tests yet, and the new product capabilities in sections 4 to 6 (C-default search, drill lenses, convert and reverse, dedupe, the space check) are not yet built or tested.

So on 2026-06-18, "proven" meant: it builds clean, **65 core tests pass,** the ledger, ingest, search, and stats core works end to end, the doctrine is locked, and the 3D Tauri GUI is in progress.

**Proof-gate priority:** the new product capabilities in sections 4 to 6 still need their own tests (convert and reverse round-trip lossless, the all-or-nothing reversal, dedupe, drill lenses, the space check) before any of them wears the **[Built]** tag.

## 10. Build path (phased, each phase ships only what is tested)

- **Phase 1, prove it:** the C-default find-anything search (MFT) plus drill (folder, text, JSON, image lenses, with the byte floor) plus the grounded-AI side panel, in the Tauri shell, fully local-first.
- **Phase 2, act and organize:** rename, two-track metadata, dedupe, rename-with-increment, faceted grouping, thumbnails, traversable actions, all reversible through the ledger.
- **Phase 3, the browser:** web rendering in the shell, geometry-aware cache, GEP transport, dimensional link drilling.

---

*Authority: subordinate to GOVERNANCE.md (intent) and helix.manifold.json (structure). The internal dimensional method behind search, drill, and storage is retained IP and is not described here. Imaginative by design, proven by rule: nothing above is presented as done unless it is tagged Built and backed by a passing test.*
