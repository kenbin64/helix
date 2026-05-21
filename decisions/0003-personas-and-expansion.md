# 0003 — v0.1 expansion: Mom, social-read, comp-codes

> **Status:** locked.
> **Supersedes:** parts of `0001-v01-scope.md` (acceptance test, ingest scope, crate list).
> **Superseded by:** none.

## Context

Three things changed after `0001` was locked, all on the same day, all from the same lived constraint:

1. **The first non-author user is named.** Ken's mother got a new computer. She is not technically savvy. She has thousands of unsorted documents (photos, scanned receipts, Word docs, PDFs, downloaded recipes, emails-saved-as-PDF) with no organizational system. She is the second person who will run HELIX, after Ken himself. Her acceptance test is **not** "publish a post to Bluesky." Her acceptance test is "find that document I scanned three years ago."

2. **Social is bidirectional.** Per `0001`, ingest from social platforms was reply-watcher only. But the search-engine-for-your-life identity (per `MANIFESTO.md` and the three-verbs framing) requires that your *feed* — the things you read — is also part of what HELIX organizes and lets you search. Replies are a fraction of social context; the timeline is the rest.

3. **Free copies are a real need.** Ken wants to give HELIX to family, beta testers, and chosen recipients without charging them. The license model (`LICENSE.md §4`, refund-impossibility-by-architecture) explicitly forbids any record connecting purchase to install. A naïve "license key in the binary" violates that. A clean mechanism must exist that gives away copies *without* making the binary identifiable.

## Decision

### 1. Two personas, both ship with v0.1

| Persona | Use-mix | Drives which crates? |
|---|---|---|
| **Ken (the publisher)** | Compose posts → Bluesky+Mastodon. Read timelines. See replies in one inbox. Search everything he wrote and everything anyone wrote back. | `helix-publish` + `helix-ingest` (replies + timelines) + `helix-ledger` + search |
| **Mom (the organizer)** | Drag a folder of documents into HELIX. Type a word. Find the document. Never touch social media. | `helix-ingest` (local files) + `helix-ledger` + search |

Both personas use **the same binary, the same first-run flow, the same UI surfaces**. Mom doesn't see Bluesky controls because she never connects an account — the destinations bar is empty for her, and the timeline strip is empty for her. The compose box is still present and works for typing notes-to-self that get appended to her ledger (rank-3 self-publish, no network).

### 2. Two acceptance tests, both must pass before v0.1 ships

**Acceptance test A — The Publisher (Ken):** identical to `0001` §"v0.1 acceptance test." Compose → publish to two platforms → reply comes back → search finds it → blake3 CID lands in OTS batch.

**Acceptance test B — The Organizer (Mom):**

1. Download `HELIX.exe`. Double-click. Compose box opens. No login, no account, no platform setup.
2. Drag a folder containing at least 100 mixed files (PDFs, .docx, .jpg, .png, .txt, .eml) onto the HELIX window.
3. Within sixty seconds, a progress bar fills as files are ingested. Each file becomes a ledger entry with full-text extraction (where extractable) and a thumbnail (where renderable).
4. Type a word that appears in the body of one of the documents. The matching documents appear in the result strip in <500 ms.
5. Click a result. The original file opens in the OS default application (HELIX does not re-implement Word).
6. Quit. Reopen. Search again. Same results.

**Both A and B must pass on a fresh laptop with zero prior configuration.** If either fails, v0.1 is not shipped.

### 3. v0.1 YES additions (on top of `0001`)

| New feature | Why it earns v0.1 | Risk discussion |
|---|---|---|
| **Local file/folder ingest** (drag-drop + watch-folder) | Acceptance test B. The organizer persona is unreachable without it. | Text extraction is heavy. v0.1 ships with: PDF (pdftotext binding), plain text, common Office via embedded libraries, EXIF for images. No OCR yet (deferred to v0.2). No video transcription. Files larger than 100 MB are referenced by path only, not copied into the ledger. |
| **Timeline read — Bluesky** | The "search across what you read" half of the search promise. | Read-only API, bounded backfill: first run pulls 24 h, then incremental. No DMs. No follower-graph traversal. Hard cap: 10 k posts/day per account. |
| **Timeline read — Mastodon** | Same. | Same shape as Bluesky reader; home timeline only, not federated firehose. |
| **Comp-code gate at download** | Operates outside the binary; preserves `LICENSE.md §4`. See §4 below. | Must never touch the binary, never embed a code, never tie a code to an install. |

### 4. Comp-code mechanism (the only legal way to give HELIX away)

**Architecture constraint:** `LICENSE.md §4.1`: no record connecting payment (or grant) to install. Therefore comp codes **live outside the binary entirely**.

**Design:**

1. **Where they exist:** in a single SQLite file on the download server (`comp_codes.db`), with schema `code TEXT PRIMARY KEY, created_ts INTEGER, claimed_ts INTEGER NULL, label TEXT, expires_ts INTEGER NULL, cohort TEXT NULL`.
2. **How they're generated:** Ken runs `helix-comp issue --count N --label "mom"` (or `--cohort "beta-2026-q3" --expires 2026-12-31`). The tool produces N codes of the form `HELIX-XXXX-XXXX-XXXX` (Base32, 60 bits of entropy each). Codes print to stdout. They are inserted into `comp_codes.db` with `claimed_ts=NULL`.
3. **How they're used:** on the download page, the user enters a code. The server checks: `exists AND claimed_ts IS NULL AND (expires_ts IS NULL OR expires_ts > now)`. If all pass: set `claimed_ts = now`, redirect to the binary download URL (signed, short-lived, single-use). If any fail: generic "invalid code" message.
4. **What the binary knows:** *nothing*. Same SHA-256 for every download — paid, comped, beta, doesn't matter. The binary cannot tell which path got the user here. This is the entire reason the mechanism works.
5. **Anti-abuse:**
   - One claim per code, enforced server-side.
   - Optional `expires_ts` for time-boxed cohorts (e.g., beta period). Expired codes can't be claimed; **previously-claimed binaries keep working forever** (no kill switch).
   - Optional `cohort` label for Ken's records ("beta-jane", "twitter-giveaway-may"). Never shipped, never visible to the recipient.
   - Rate limit on the download page: max 10 claim attempts per IP per hour.
6. **What's NOT done:**
   - No email collection. Ever.
   - No "register your code" step.
   - No telemetry from claimed-binary back to the server. The binary never phones home about its origin.
   - No code revocation after claim. A claim is permanent; the binary is forever.

**Crate / tool placement:** `helix-comp` is a tiny CLI binary under `tools/helix-comp/`, not a workspace member of the user-facing crates. It runs on Ken's machine and on the download server only. Recipients never see it.

### 5. Updated crate list

```
crates/
├── helix-core/        # unchanged
├── helix-identity/    # unchanged
├── helix-ledger/      # unchanged
├── helix-publish/     # unchanged: Bluesky + Mastodon adapters
├── helix-ingest/      # EXPANDED: reply-watcher + timeline-reader + local-file ingest
├── helix-provenance/  # unchanged
└── helix-shell/       # unchanged (Tauri host)
tools/
└── helix-comp/        # NEW: comp-code CLI (Ken-only; never shipped to users)
ui/                    # EXPANDED: + drag-drop zone, + timeline strip, + document result tiles
```

Still seven user-facing crates. `helix-comp` is operator-side only.

### 6. Updated rejected scope-expansions

| Proposal | Why still rejected for v0.1 |
|---|---|
| "OCR for scanned documents" | Tesseract integration adds 50+ MB to the binary and weeks of QA. Mom's *digitally-typed* documents work at v0.1. Scans show up in search by filename and EXIF date only. v0.2. |
| "Watch every folder on the machine automatically" | Too invasive for a first run. User explicitly drags or explicitly opts in to a watch list. |
| "Federated timeline / global timeline" | Volume is unbounded. Home timeline only. |
| "DM ingest from social platforms" | Each platform's DM API has different consent semantics. Defer to v0.2 with per-platform legal review. |

## Consequences

- `helix-ingest` becomes the largest crate at v0.1. It owns three subsystems: reply-watcher, timeline-reader, file-ingest. Plan ~1500 lines, possibly split into submodules.
- The download flow now has two paths (paid via Stripe checkout + comp-code), but the binary delivery is identical for both. The download server gains a `comp_codes.db` and one route.
- MANIFESTO.md and README.md must name Mom alongside Ken as persona zero. Done in the same commit as this decision.
- `helix.manifold.json` adds a `personas` block and a `comp_codes` block under economic model. Done in the same commit.

## Open questions (do not block v0.1)

- Whether `helix-comp` should support code generation from a deterministic seed (so Ken can recreate his code list from a passphrase). Probably yes; tracked for v0.2.
- Whether comp codes should be transferable (re-issuable if the recipient loses theirs before claim). Per §4: no — codes are one-shot. If a recipient loses an unclaimed code, Ken issues a new one. This is cheap.
