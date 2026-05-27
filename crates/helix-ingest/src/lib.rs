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
//! This crate currently provides social archive contract types plus a local
//! Bluesky ingest adapter stub for owned-record and lens-record capture.

#![doc(html_root_url = "https://docs.rs/helix-ingest/0.1.0")]

use std::time::{SystemTime, UNIX_EPOCH};

use helix_publish::Platform;

pub mod dimensional;
pub use dimensional::{DimensionalLevel, Pivot, collapse_cycle};

/// Storage mode for archived social records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveMode {
	/// Full payload owned/authored by the user.
	Owned,
	/// Pointer + user note for content not owned by the user.
	Lens,
}

/// One normalized inbound social archive record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveRecord {
	/// Source platform.
	pub platform: Platform,
	/// Account handle used for ingestion.
	pub handle: String,
	/// Platform-native id or logical reference.
	pub remote_id: String,
	/// Canonical source URI where available.
	pub source_uri: String,
	/// Optional local note.
	pub note: String,
	/// Ownership mode for this record.
	pub mode: ArchiveMode,
	/// Milliseconds since unix epoch when record was archived.
	pub archived_at_ms: u128,
}

/// Errors returned by social ingest adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestError {
	/// Handle or source values are malformed.
	InvalidInput,
}

impl std::fmt::Display for IngestError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::InvalidInput => write!(f, "invalid social ingest input"),
		}
	}
}

impl std::error::Error for IngestError {}

/// Contract for mapping remote social state into archive records.
pub trait SocialIngestAdapter {
	/// Archive an authored/owned social record.
	fn archive_owned(&self, handle: &str, remote_id: &str, text: &str) -> Result<ArchiveRecord, IngestError>;

	/// Archive a non-owned record as a lens reference.
	fn archive_lens(&self, handle: &str, source_uri: &str, note: &str) -> Result<ArchiveRecord, IngestError>;
}

/// Local Bluesky ingest adapter stub.
#[derive(Debug, Default, Clone, Copy)]
pub struct BlueskyIngestAdapter;

impl SocialIngestAdapter for BlueskyIngestAdapter {
	fn archive_owned(&self, handle: &str, remote_id: &str, text: &str) -> Result<ArchiveRecord, IngestError> {
		if !is_valid(handle) || remote_id.trim().is_empty() || text.trim().is_empty() {
			return Err(IngestError::InvalidInput);
		}
		let source_uri = format!("at://{}/app.bsky.feed.post/{}", handle, remote_id);
		Ok(ArchiveRecord {
			platform: Platform::Bluesky,
			handle: handle.to_string(),
			remote_id: remote_id.to_string(),
			source_uri,
			note: text.to_string(),
			mode: ArchiveMode::Owned,
			archived_at_ms: now_ms(),
		})
	}

	fn archive_lens(&self, handle: &str, source_uri: &str, note: &str) -> Result<ArchiveRecord, IngestError> {
		if !is_valid(handle) || source_uri.trim().is_empty() {
			return Err(IngestError::InvalidInput);
		}
		Ok(ArchiveRecord {
			platform: Platform::Bluesky,
			handle: handle.to_string(),
			remote_id: format!("lens-{}", blake3::hash(source_uri.as_bytes()).to_hex()[..12].to_string()),
			source_uri: source_uri.to_string(),
			note: note.to_string(),
			mode: ArchiveMode::Lens,
			archived_at_ms: now_ms(),
		})
	}
}

fn is_valid(handle: &str) -> bool {
	let trimmed = handle.trim();
	!trimmed.is_empty() && trimmed.contains('.') && !trimmed.contains(' ')
}

/// Validates a bare Mastodon local username (no domain part).
fn is_valid_mastodon_handle(handle: &str) -> bool {
	let trimmed = handle.trim();
	!trimmed.is_empty() && !trimmed.contains(' ')
}

/// Local Mastodon ingest adapter stub.
#[derive(Debug, Clone)]
pub struct MastodonIngestAdapter {
	/// Mastodon instance domain, e.g. `mastodon.social`.
	pub instance: String,
}

impl SocialIngestAdapter for MastodonIngestAdapter {
	fn archive_owned(&self, handle: &str, remote_id: &str, text: &str) -> Result<ArchiveRecord, IngestError> {
		if !is_valid_mastodon_handle(handle) || remote_id.trim().is_empty() || text.trim().is_empty() {
			return Err(IngestError::InvalidInput);
		}
		let instance = self.instance.trim_start_matches("https://").trim_start_matches("http://");
		let source_uri = format!("https://{}/@{}/{}", instance, handle, remote_id);
		Ok(ArchiveRecord {
			platform: Platform::Mastodon,
			handle: handle.to_string(),
			remote_id: remote_id.to_string(),
			source_uri,
			note: text.to_string(),
			mode: ArchiveMode::Owned,
			archived_at_ms: now_ms(),
		})
	}

	fn archive_lens(&self, handle: &str, source_uri: &str, note: &str) -> Result<ArchiveRecord, IngestError> {
		if !is_valid_mastodon_handle(handle) || source_uri.trim().is_empty() {
			return Err(IngestError::InvalidInput);
		}
		Ok(ArchiveRecord {
			platform: Platform::Mastodon,
			handle: handle.to_string(),
			remote_id: format!("lens-{}", &blake3::hash(source_uri.as_bytes()).to_hex()[..12]),
			source_uri: source_uri.to_string(),
			note: note.to_string(),
			mode: ArchiveMode::Lens,
			archived_at_ms: now_ms(),
		})
	}
}

fn now_ms() -> u128 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("system time before unix epoch")
		.as_millis()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn owned_archive_record_is_created() {
		let adapter = BlueskyIngestAdapter;
		let rec = adapter
			.archive_owned("ken.example", "abc123", "authored text")
			.expect("owned record");
		assert_eq!(rec.mode, ArchiveMode::Owned);
		assert!(rec.source_uri.starts_with("at://ken.example/"));
	}

	#[test]
	fn lens_archive_record_is_created() {
		let adapter = BlueskyIngestAdapter;
		let rec = adapter
			.archive_lens("ken.example", "https://example.com/post/1", "important context")
			.expect("lens record");
		assert_eq!(rec.mode, ArchiveMode::Lens);
		assert!(rec.remote_id.starts_with("lens-"));
	}

	#[test]
	fn mastodon_owned_archive_record_is_created() {
		let adapter = MastodonIngestAdapter { instance: "mastodon.social".to_string() };
		let rec = adapter
			.archive_owned("ken", "109876543210", "authored toot")
			.expect("owned record");
		assert_eq!(rec.mode, ArchiveMode::Owned);
		assert_eq!(rec.source_uri, "https://mastodon.social/@ken/109876543210");
	}

	#[test]
	fn mastodon_lens_archive_record_is_created() {
		let adapter = MastodonIngestAdapter { instance: "mastodon.social".to_string() };
		let rec = adapter
			.archive_lens("ken", "https://mastodon.social/@other/109876543211", "")
			.expect("lens record");
		assert_eq!(rec.mode, ArchiveMode::Lens);
		assert!(rec.remote_id.starts_with("lens-"));
	}
}
