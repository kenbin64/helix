//! # helix-shell
//!
//! Tauri 2.0 host. Will eventually own:
//!
//! - one compose window,
//! - a destinations bar (Bluesky / Mastodon checkboxes),
//! - a history strip,
//! - a search box (FTS5 over `helix-ledger`).
//!
//! At this scaffold stage the crate is a pure-Rust library so the workspace
//! builds without requiring the Tauri CLI. The Tauri dependency, the
//! `tauri.conf.json`, and the `ui/` integration land in the next pass.
//!
//! For local computer testing right now, `helix-shell` also ships a simple
//! CLI binary (`src/main.rs`) with:
//!
//! - `ingest <path>`
//! - `search <query> [--json]`
//! - `stats`
//!
//! The ingest command skips known build/cache directories and binary-like
//! files to keep local indexing focused on useful search text.

#![doc(html_root_url = "https://docs.rs/helix-shell/0.1.0")]
