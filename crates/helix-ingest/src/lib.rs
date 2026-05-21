//! # helix-ingest
//!
//! Inbound to the ledger. Per `decisions/0003-personas-and-expansion.md`, this
//! crate owns three subsystems at v0.1:
//!
//! 1. **Reply-watcher** — Bluesky + Mastodon, polls for replies to posts the
//!    user published through `helix-publish`.
//! 2. **Timeline-reader** — Bluesky + Mastodon home timelines, bounded
//!    backfill (24 h on first run, then incremental). Home only — not
//!    federated firehose, not DMs.
//! 3. **File-ingest** — drag-drop and watch-folder for local documents.
//!    Text-extractable formats only at v0.1 (PDF, plain text, common Office,
//!    image EXIF). No OCR, no video transcription — those are v0.2.
//!
//! Per `decisions/0001-v01-scope.md`: the Facebook DTYI ingester remains
//! deferred. "It is the bait that has sunk every prior project. Defer until
//! publish-and-reply is rock-solid."
//!
//! **Not yet implemented.** Placeholder so the workspace builds.

#![doc(html_root_url = "https://docs.rs/helix-ingest/0.1.0")]
