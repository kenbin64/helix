//! # helix-publish
//!
//! Outbound adapters. At v0.1: Bluesky + Mastodon. No others.
//! See `decisions/0001-v01-scope.md` for the rejected scope-expansions.
//!
//! This crate currently provides contract types plus a local Bluesky adapter
//! stub that can be exercised end-to-end before network APIs are wired.

#![doc(html_root_url = "https://docs.rs/helix-publish/0.1.0")]

use std::time::{SystemTime, UNIX_EPOCH};

/// Supported outbound social platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
	/// Bluesky (AT Protocol).
	Bluesky,
	/// Mastodon (ActivityPub).
	Mastodon,
}

/// Connection state for one platform account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedAccount {
	/// Platform for this account.
	pub platform: Platform,
	/// User-facing account handle.
	pub handle: String,
	/// Scope grant summary.
	pub scopes: Vec<String>,
	/// Milliseconds since unix epoch when connected.
	pub connected_at_ms: u128,
}

/// Outbound publish request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishRequest {
	/// Content to publish.
	pub text: String,
	/// Optional media references (CID/path/URI).
	pub media_refs: Vec<String>,
}

/// Result from an outbound publish attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishReceipt {
	/// Platform for this publish.
	pub platform: Platform,
	/// Account handle that sent the post.
	pub handle: String,
	/// Platform-native post id.
	pub post_id: String,
	/// Best known permalink.
	pub permalink: String,
	/// Milliseconds since unix epoch when published.
	pub published_at_ms: u128,
}

/// Errors produced by social adapter operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialError {
	/// Handle format is invalid for the adapter.
	InvalidHandle,
	/// Request body is empty or invalid.
	InvalidRequest,
}

impl std::fmt::Display for SocialError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::InvalidHandle => write!(f, "invalid social handle"),
			Self::InvalidRequest => write!(f, "invalid social publish request"),
		}
	}
}

impl std::error::Error for SocialError {}

/// Common adapter contract for connection + publish.
pub trait PublisherAdapter {
	/// Connect an account handle to this adapter.
	fn connect(&self, handle: &str) -> Result<ConnectedAccount, SocialError>;

	/// Publish content for a previously connected account.
	fn publish(
		&self,
		account: &ConnectedAccount,
		request: &PublishRequest,
	) -> Result<PublishReceipt, SocialError>;
}

/// Local Bluesky adapter stub for early end-to-end testing.
#[derive(Debug, Default, Clone, Copy)]
pub struct BlueskyAdapter;

impl PublisherAdapter for BlueskyAdapter {
	fn connect(&self, handle: &str) -> Result<ConnectedAccount, SocialError> {
		if !is_valid_bluesky_handle(handle) {
			return Err(SocialError::InvalidHandle);
		}
		Ok(ConnectedAccount {
			platform: Platform::Bluesky,
			handle: handle.to_string(),
			scopes: vec!["write:post".to_string(), "read:post".to_string()],
			connected_at_ms: now_ms(),
		})
	}

	fn publish(
		&self,
		account: &ConnectedAccount,
		request: &PublishRequest,
	) -> Result<PublishReceipt, SocialError> {
		if account.platform != Platform::Bluesky || !is_valid_bluesky_handle(&account.handle) {
			return Err(SocialError::InvalidHandle);
		}
		if request.text.trim().is_empty() {
			return Err(SocialError::InvalidRequest);
		}

		let published_at_ms = now_ms();
		let material = format!("{}|{}|{}", account.handle, request.text, published_at_ms);
		let digest = blake3::hash(material.as_bytes()).to_hex().to_string();
		let post_id = format!("bsky-{}", &digest[..16]);
		let permalink = format!("https://bsky.app/profile/{}/post/{}", account.handle, post_id);

		Ok(PublishReceipt {
			platform: Platform::Bluesky,
			handle: account.handle.clone(),
			post_id,
			permalink,
			published_at_ms,
		})
	}
}

fn is_valid_bluesky_handle(handle: &str) -> bool {
	let trimmed = handle.trim();
	let mut parts = trimmed.split('.');
	let Some(first) = parts.next() else {
		return false;
	};
	if first.is_empty() {
		return false;
	}
	if !first.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
		return false;
	}
	parts.any(|p| !p.is_empty())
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
	fn bluesky_connect_and_publish_roundtrip() {
		let adapter = BlueskyAdapter;
		let account = adapter.connect("ken.example").expect("connect");
		let receipt = adapter
			.publish(
				&account,
				&PublishRequest {
					text: "hello manifold".to_string(),
					media_refs: vec![],
				},
			)
			.expect("publish");

		assert_eq!(receipt.platform, Platform::Bluesky);
		assert!(receipt.post_id.starts_with("bsky-"));
		assert!(receipt.permalink.contains("bsky.app/profile/ken.example/post/"));
	}

	#[test]
	fn invalid_handle_fails_connect() {
		let adapter = BlueskyAdapter;
		assert_eq!(adapter.connect("bad handle"), Err(SocialError::InvalidHandle));
	}
}
