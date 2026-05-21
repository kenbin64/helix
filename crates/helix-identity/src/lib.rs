//! # helix-identity
//!
//! Silent Ed25519 keypair generation and storage. Owns the SPARK substrate
//! (rank 1 of the 7-layer helix).
//!
//! Per `decisions/0001-v01-scope.md`: at v0.1 there is no login, no email, no
//! account screen. The first time HELIX opens, an Ed25519 keypair is generated
//! and persisted to the OS keychain (or an encrypted file fallback). The user
//! never sees a "create account" UI.
//!
//! **Not yet implemented.** This crate is a placeholder so the workspace builds.

#![doc(html_root_url = "https://docs.rs/helix-identity/0.1.0")]
