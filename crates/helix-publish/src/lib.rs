//! # helix-publish
//!
//! Outbound adapters. At v0.1: Bluesky + Mastodon. No others.
//! See `decisions/0001-v01-scope.md` for the rejected scope-expansions.
//!
//! This crate provides contract types and real Bluesky HTTP integration.

#![doc(html_root_url = "https://docs.rs/helix-publish/0.1.0")]

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{SecondsFormat, Utc};
use reqwest::blocking::Client;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};

/// Supported outbound social platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
	/// Bluesky (AT Protocol).
	Bluesky,
	/// Mastodon (ActivityPub).
	Mastodon,
}

/// ATProto access tokens are documented to expire in 2 hours.
pub const ACCESS_TOKEN_LIFETIME_MS: i64 = 2 * 60 * 60 * 1000;
/// Refresh slack: F₈ minutes before expiry triggers preemptive renewal.
pub const TOKEN_REFRESH_SLACK_MS: i64 = 21 * 60 * 1000;

/// Connection state for one platform account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedAccount {
	/// Platform for this account.
	pub platform: Platform,
	/// User-facing account handle.
	pub handle: String,
	/// Scope grant summary.
	pub scopes: Vec<String>,
	/// ATProto DID for this account.
	pub did: Option<String>,
	/// Session access token.
	pub access_jwt: Option<String>,
	/// Refresh token for renewing access without re-auth.
	pub refresh_jwt: Option<String>,
	/// Milliseconds since unix epoch when this token expires.
	pub expires_at_ms: i64,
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
	/// Required auth material is missing.
	AuthRequired,
	/// HTTP transport or API response failed.
	Network(String),
	/// Refresh token is expired; full re-auth required.
	SessionExpired,
}

impl std::fmt::Display for SocialError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::InvalidHandle => write!(f, "invalid social handle"),
			Self::InvalidRequest => write!(f, "invalid social publish request"),
			Self::AuthRequired => write!(f, "social auth required (check platform credentials)"),
			Self::Network(message) => write!(f, "social network error: {message}"),
			Self::SessionExpired => write!(f, "bluesky session expired (re-run connect-bluesky)"),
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

/// Bluesky adapter backed by ATProto HTTP APIs.
#[derive(Debug, Clone)]
pub struct BlueskyAdapter {
	service_base: String,
	app_password: Option<String>,
	http: Client,
}

impl Default for BlueskyAdapter {
	fn default() -> Self {
		Self::new(std::env::var("BLUESKY_APP_PASSWORD").ok())
	}
}

impl BlueskyAdapter {
	/// Build a new adapter using the default Bluesky public service base URL.
	pub fn new(app_password: Option<String>) -> Self {
		Self {
			service_base: "https://bsky.social".to_string(),
			app_password,
			http: Client::new(),
		}
	}
}

impl PublisherAdapter for BlueskyAdapter {
	fn connect(&self, handle: &str) -> Result<ConnectedAccount, SocialError> {
		if !is_valid_bluesky_handle(handle) {
			return Err(SocialError::InvalidHandle);
		}

		let password = self
			.app_password
			.as_ref()
			.ok_or(SocialError::AuthRequired)?;
		let endpoint = format!(
			"{}/xrpc/com.atproto.server.createSession",
			self.service_base
		);
		let response = self
			.http
			.post(endpoint)
			.header(CONTENT_TYPE, "application/json")
			.json(&CreateSessionRequest {
				identifier: handle,
				password,
			})
			.send()
			.map_err(|e| SocialError::Network(e.to_string()))?;
		if !response.status().is_success() {
			let code = response.status();
			let body = response.text().unwrap_or_default();
			return Err(SocialError::Network(format!(
				"createSession failed ({code}): {body}"
			)));
		}
		let session: CreateSessionResponse = response
			.json()
			.map_err(|e| SocialError::Network(e.to_string()))?;

		Ok(ConnectedAccount {
			platform: Platform::Bluesky,
			handle: session.handle,
			scopes: vec!["write:post".to_string(), "read:post".to_string()],
			did: Some(session.did),
			access_jwt: Some(session.access_jwt),
			refresh_jwt: Some(session.refresh_jwt),
			expires_at_ms: now_ms() as i64 + ACCESS_TOKEN_LIFETIME_MS,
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
		let did = account.did.as_ref().ok_or(SocialError::AuthRequired)?;
		let access_jwt = account
			.access_jwt
			.as_ref()
			.ok_or(SocialError::AuthRequired)?;

		let endpoint = format!(
			"{}/xrpc/com.atproto.repo.createRecord",
			self.service_base
		);
		let response = self
			.http
			.post(endpoint)
			.header(CONTENT_TYPE, "application/json")
			.header(AUTHORIZATION, format!("Bearer {access_jwt}"))
			.json(&CreateRecordRequest {
				repo: did,
				collection: "app.bsky.feed.post",
				record: PostRecord {
					type_field: "app.bsky.feed.post",
					text: request.text.trim(),
					created_at: &rfc3339_now(),
				},
			})
			.send()
			.map_err(|e| SocialError::Network(e.to_string()))?;
		if !response.status().is_success() {
			let code = response.status();
			let body = response.text().unwrap_or_default();
			return Err(SocialError::Network(format!(
				"createRecord failed ({code}): {body}"
			)));
		}
		let record: CreateRecordResponse = response
			.json()
			.map_err(|e| SocialError::Network(e.to_string()))?;

		let published_at_ms = now_ms();
		let post_id = parse_post_rkey(&record.uri)
			.ok_or_else(|| SocialError::Network(format!("unexpected AT URI: {}", record.uri)))?;
		let permalink = format!("https://bsky.app/profile/{}/post/{}", account.handle, post_id);

		Ok(PublishReceipt {
			platform: Platform::Bluesky,
			handle: account.handle.clone(),
			post_id: post_id.to_string(),
			permalink,
			published_at_ms,
		})
	}
}

impl BlueskyAdapter {
	/// Renew an access token using the stored refresh token.
	///
	/// Returns `SocialError::SessionExpired` when the refresh token itself has
	/// expired and the caller must fall back to full re-auth via [`connect`].
	pub fn refresh_session(&self, refresh_jwt: &str) -> Result<ConnectedAccount, SocialError> {
		let endpoint = format!(
			"{}/xrpc/com.atproto.server.refreshSession",
			self.service_base
		);
		let response = self
			.http
			.post(endpoint)
			.header(AUTHORIZATION, format!("Bearer {refresh_jwt}"))
			.send()
			.map_err(|e| SocialError::Network(e.to_string()))?;

		let status = response.status();
		if status == 400 || status == 401 {
			return Err(SocialError::SessionExpired);
		}
		if !status.is_success() {
			let body = response.text().unwrap_or_default();
			return Err(SocialError::Network(format!(
				"refreshSession failed ({status}): {body}"
			)));
		}
		let session: RefreshSessionResponse = response
			.json()
			.map_err(|e| SocialError::Network(e.to_string()))?;

		Ok(ConnectedAccount {
			platform: Platform::Bluesky,
			handle: session.handle,
			scopes: vec!["write:post".to_string(), "read:post".to_string()],
			did: Some(session.did),
			access_jwt: Some(session.access_jwt),
			refresh_jwt: Some(session.refresh_jwt),
			expires_at_ms: now_ms() as i64 + ACCESS_TOKEN_LIFETIME_MS,
			connected_at_ms: now_ms(),
		})
	}
}

#[derive(Debug, Serialize)]
struct CreateSessionRequest<'a> {
	identifier: &'a str,
	password: &'a str,
}

#[derive(Debug, Deserialize)]
struct CreateSessionResponse {
	did: String,
	handle: String,
	#[serde(rename = "accessJwt")]
	access_jwt: String,
	#[serde(rename = "refreshJwt")]
	refresh_jwt: String,
}

#[derive(Debug, Deserialize)]
struct RefreshSessionResponse {
	did: String,
	handle: String,
	#[serde(rename = "accessJwt")]
	access_jwt: String,
	#[serde(rename = "refreshJwt")]
	refresh_jwt: String,
}

#[derive(Debug, Serialize)]
struct CreateRecordRequest<'a> {
	repo: &'a str,
	collection: &'a str,
	record: PostRecord<'a>,
}

#[derive(Debug, Serialize)]
struct PostRecord<'a> {
	#[serde(rename = "$type")]
	type_field: &'a str,
	text: &'a str,
	#[serde(rename = "createdAt")]
	created_at: &'a str,
}

#[derive(Debug, Deserialize)]
struct CreateRecordResponse {
	uri: String,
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

/// Mastodon adapter backed by ActivityPub HTTP APIs.
#[derive(Debug, Clone)]
pub struct MastodonAdapter {
	instance_base: String,
	access_token: Option<String>,
	http: Client,
}

impl MastodonAdapter {
	/// Build a new adapter for the given Mastodon instance.
	///
	/// `instance` may be bare (`mastodon.social`) or include the scheme
	/// (`https://mastodon.social`). HTTPS is assumed when the scheme is absent.
	pub fn new(instance: impl Into<String>, access_token: Option<String>) -> Self {
		let raw = instance.into();
		let instance_base = if raw.starts_with("http://") || raw.starts_with("https://") {
			raw.trim_end_matches('/').to_string()
		} else {
			format!("https://{}", raw.trim_end_matches('/'))
		};
		Self {
			instance_base,
			access_token,
			http: Client::new(),
		}
	}

	/// Base URL for this instance (with scheme, no trailing slash).
	pub fn instance(&self) -> &str {
		&self.instance_base
	}
}

impl Default for MastodonAdapter {
	fn default() -> Self {
		Self::new(
			std::env::var("MASTODON_INSTANCE")
				.unwrap_or_else(|_| "mastodon.social".to_string()),
			std::env::var("MASTODON_ACCESS_TOKEN").ok(),
		)
	}
}

impl PublisherAdapter for MastodonAdapter {
	fn connect(&self, handle: &str) -> Result<ConnectedAccount, SocialError> {
		if handle.trim().is_empty() {
			return Err(SocialError::InvalidHandle);
		}
		let token = self.access_token.as_ref().ok_or(SocialError::AuthRequired)?;
		let endpoint = format!("{}/api/v1/accounts/verify_credentials", self.instance_base);
		let response = self
			.http
			.get(endpoint)
			.header(AUTHORIZATION, format!("Bearer {token}"))
			.send()
			.map_err(|e| SocialError::Network(e.to_string()))?;
		let status = response.status();
		if status == 401 || status == 403 {
			return Err(SocialError::AuthRequired);
		}
		if !status.is_success() {
			let body = response.text().unwrap_or_default();
			return Err(SocialError::Network(format!(
				"verify_credentials failed ({status}): {body}"
			)));
		}
		let creds: VerifyCredentialsResponse = response
			.json()
			.map_err(|e| SocialError::Network(e.to_string()))?;
		Ok(ConnectedAccount {
			platform: Platform::Mastodon,
			handle: creds.username,
			scopes: vec!["write:statuses".to_string(), "read:accounts".to_string()],
			did: None,
			access_jwt: Some(token.clone()),
			refresh_jwt: None,
			// Mastodon user tokens do not expire unless explicitly revoked.
			expires_at_ms: i64::MAX,
			connected_at_ms: now_ms(),
		})
	}

	fn publish(
		&self,
		account: &ConnectedAccount,
		request: &PublishRequest,
	) -> Result<PublishReceipt, SocialError> {
		if account.platform != Platform::Mastodon || account.handle.trim().is_empty() {
			return Err(SocialError::InvalidHandle);
		}
		if request.text.trim().is_empty() {
			return Err(SocialError::InvalidRequest);
		}
		let token = account.access_jwt.as_ref().ok_or(SocialError::AuthRequired)?;
		let endpoint = format!("{}/api/v1/statuses", self.instance_base);
		let response = self
			.http
			.post(endpoint)
			.header(AUTHORIZATION, format!("Bearer {token}"))
			.header(CONTENT_TYPE, "application/json")
			.json(&CreateStatusRequest {
				status: request.text.trim(),
			})
			.send()
			.map_err(|e| SocialError::Network(e.to_string()))?;
		let status = response.status();
		if status == 401 || status == 403 {
			return Err(SocialError::AuthRequired);
		}
		if !status.is_success() {
			let body = response.text().unwrap_or_default();
			return Err(SocialError::Network(format!(
				"create status failed ({status}): {body}"
			)));
		}
		let created: CreateStatusResponse = response
			.json()
			.map_err(|e| SocialError::Network(e.to_string()))?;
		Ok(PublishReceipt {
			platform: Platform::Mastodon,
			handle: account.handle.clone(),
			post_id: created.id,
			permalink: created.url,
			published_at_ms: now_ms(),
		})
	}
}

#[derive(Debug, Deserialize)]
struct VerifyCredentialsResponse {
	username: String,
}

#[derive(Debug, Serialize)]
struct CreateStatusRequest<'a> {
	status: &'a str,
}

#[derive(Debug, Deserialize)]
struct CreateStatusResponse {
	id: String,
	url: String,
}

fn now_ms() -> u128 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("system time before unix epoch")
		.as_millis()
}

/// Compute a HUID (Helix Unique Identifier) for a published entry.
///
/// HUID is a vault-private, stable identifier for outbound content:
///
/// ```text
/// blake3(cid_salt || "huid-v1" || canonical_cid_hex)
/// ```
///
/// * `cid_salt` — 32-byte vault salt from `HelixIdentity::cid_salt()`.
/// * `text`     — canonical text of the published content (before any
///                platform trimming — pass `text.trim()` to match what
///                adapters actually send).
///
/// The canonical CID (`blake3(text_bytes)`) is computed internally so the
/// caller only needs to supply the raw text.
pub fn compute_huid(cid_salt: &[u8; 32], text: &str) -> String {
	// Canonical CID: un-salted blake3 of text bytes (public, reproducible).
	let canonical_cid = blake3::hash(text.as_bytes()).to_hex().to_string();
	// HUID: blake3(cid_salt || "huid-v1" || canonical_cid_hex)
	let mut hasher = blake3::Hasher::new();
	hasher.update(cid_salt);
	hasher.update(b"huid-v1");
	hasher.update(canonical_cid.as_bytes());
	hasher.finalize().to_hex().to_string()
}

fn rfc3339_now() -> String {
	Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_post_rkey(uri: &str) -> Option<&str> {
	let mut parts = uri.split('/');
	parts.next_back()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn compute_huid_is_deterministic() {
		let salt = [1u8; 32];
		let h1 = compute_huid(&salt, "hello world");
		let h2 = compute_huid(&salt, "hello world");
		assert_eq!(h1, h2);
	}

	#[test]
	fn compute_huid_is_vault_private() {
		let salt_a = [1u8; 32];
		let salt_b = [2u8; 32];
		let h_a = compute_huid(&salt_a, "hello world");
		let h_b = compute_huid(&salt_b, "hello world");
		assert_ne!(h_a, h_b, "same text, different vault → different HUID");
	}

	#[test]
	fn compute_huid_returns_64_char_hex() {
		let salt = [0u8; 32];
		let huid = compute_huid(&salt, "test");
		assert_eq!(huid.len(), 64, "blake3 produces 32 bytes = 64 hex chars");
		assert!(huid.chars().all(|c| c.is_ascii_hexdigit()), "HUID must be hex");
	}

	#[test]
	fn connect_requires_auth_material() {
		let adapter = BlueskyAdapter::default();
		assert_eq!(adapter.connect("ken.example"), Err(SocialError::AuthRequired));
	}

	#[test]
	fn invalid_handle_fails_connect() {
		let adapter = BlueskyAdapter::default();
		assert_eq!(adapter.connect("bad handle"), Err(SocialError::InvalidHandle));
	}

	#[test]
	fn parse_post_rkey_handles_at_uri() {
		let uri = "at://did:plc:abc123/app.bsky.feed.post/3lnv5v4x4xk2u";
		assert_eq!(parse_post_rkey(uri), Some("3lnv5v4x4xk2u"));
	}

	#[test]
	fn connect_mastodon_requires_access_token() {
		let adapter = MastodonAdapter::new("mastodon.social", None);
		assert_eq!(adapter.connect("ken"), Err(SocialError::AuthRequired));
	}

	#[test]
	fn connect_mastodon_rejects_empty_handle() {
		let adapter = MastodonAdapter::new("mastodon.social", Some("tok".to_string()));
		assert_eq!(adapter.connect(""), Err(SocialError::InvalidHandle));
	}

	#[test]
	fn mastodon_publish_requires_access_jwt() {
		let adapter = MastodonAdapter::new("mastodon.social", Some("tok".to_string()));
		let account = ConnectedAccount {
			platform: Platform::Mastodon,
			handle: "ken".to_string(),
			scopes: vec![],
			did: None,
			access_jwt: None,
			refresh_jwt: None,
			expires_at_ms: i64::MAX,
			connected_at_ms: 0,
		};
		let req = PublishRequest { text: "hello".to_string(), media_refs: vec![] };
		assert_eq!(adapter.publish(&account, &req), Err(SocialError::AuthRequired));
	}
}
