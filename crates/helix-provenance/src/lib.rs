//! # helix-provenance
//!
//! OpenTimestamps batcher + verify CLI. Anchors blake3 CIDs to the Bitcoin
//! blockchain via existing OTS calendar servers. Cost to HELIX: $0.
//!
//! See `ARCHITECTURE.md §3.1` for the protocol; see `helix.manifold.json`
//! `authorship_proof` block for the spec.
//!
//! ## v0.1 scope
//!
//! Submit CIDs to the OTS calendar (`anchor_cid`), store the returned proof
//! blob locally, and detect confirmation status (`parse_ots_status`).
//! Proof upgrade (fetching the completed proof after Bitcoin confirmation) and
//! full offline verification are deferred to v0.2.

#![doc(html_root_url = "https://docs.rs/helix-provenance/0.1.0")]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use reqwest::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};

/// Bitcoin block attestation tag in the OTS binary proof format.
///
/// Presence of these 8 bytes anywhere in the proof blob indicates the hash has
/// been confirmed in a Bitcoin block (within the ~24-hour OTS anchor window).
/// Defined in the OpenTimestamps spec as `TAG_BITCOIN_ATTESTATION`.
const BITCOIN_ATTESTATION_TAG: &[u8] = &[0x05, 0x88, 0x96, 0x0d, 0x73, 0xd7, 0x19, 0x16];

/// Default OTS calendar base URL.
const DEFAULT_CALENDAR: &str = "https://a.pool.opentimestamps.org";

/// Errors from provenance operations.
#[derive(Debug)]
pub enum ProvenanceError {
	/// IO failure reading or writing the local proof store.
	Io(io::Error),
	/// HTTP error communicating with the OTS calendar.
	Network(String),
	/// CID string is not valid 64-char lowercase blake3 hex.
	InvalidCid(String),
}

impl std::fmt::Display for ProvenanceError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Io(e) => write!(f, "provenance io error: {e}"),
			Self::Network(msg) => write!(f, "provenance network error: {msg}"),
			Self::InvalidCid(cid) => write!(f, "invalid CID (expected 64-char blake3 hex): {cid}"),
		}
	}
}

impl std::error::Error for ProvenanceError {}

impl From<io::Error> for ProvenanceError {
	fn from(e: io::Error) -> Self {
		Self::Io(e)
	}
}

/// Anchor status for a submitted CID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorStatus {
	/// OTS calendar accepted the hash; Bitcoin block not yet committed (≤ 24 h).
	Pending,
	/// OTS proof contains a Bitcoin block attestation — anchor is confirmed.
	Confirmed,
}

impl std::fmt::Display for AnchorStatus {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Pending => write!(f, "pending"),
			Self::Confirmed => write!(f, "confirmed"),
		}
	}
}

/// One anchoring record persisted in the local provenance store.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnchorRecord {
	/// blake3 CID hex string (64 chars) that was anchored.
	pub cid: String,
	/// Milliseconds since epoch when anchor was submitted.
	pub submitted_at_ms: u128,
	/// Raw OTS proof bytes from the calendar, hex-encoded for JSON storage.
	pub ots_proof_hex: String,
}

impl AnchorRecord {
	/// Decode the stored hex proof back to raw bytes.
	#[must_use]
	pub fn ots_proof_bytes(&self) -> Vec<u8> {
		(0..self.ots_proof_hex.len())
			.step_by(2)
			.map(|i| {
				u8::from_str_radix(&self.ots_proof_hex[i..i + 2], 16).unwrap_or(0)
			})
			.collect()
	}

	/// Return this record's anchor status without a network call.
	#[must_use]
	pub fn status(&self) -> AnchorStatus {
		parse_ots_status(&self.ots_proof_bytes())
	}
}

/// Per-vault provenance store — manages OTS proof records under
/// `<vault_root>/proofs/`.
pub struct ProvenanceStore {
	proofs_dir: PathBuf,
	http: Client,
	calendar_base: String,
}

impl ProvenanceStore {
	/// Open (or create) the provenance store at `<vault_root>/proofs/`.
	pub fn open(vault_root: &Path) -> io::Result<Self> {
		Self::open_with_calendar(vault_root, DEFAULT_CALENDAR)
	}

	/// Open with a custom OTS calendar base URL.
	///
	/// Useful for pointing at an alternate calendar or a test double.
	pub fn open_with_calendar(vault_root: &Path, calendar_base: &str) -> io::Result<Self> {
		let proofs_dir = vault_root.join("proofs");
		fs::create_dir_all(&proofs_dir)?;
		Ok(Self {
			proofs_dir,
			http: Client::new(),
			calendar_base: calendar_base.to_string(),
		})
	}

	/// Submit a CID to the OTS calendar and store the returned proof locally.
	///
	/// The submission payload is the 32 raw bytes decoded from the CID hex.
	/// The OTS calendar aggregates submitted hashes into a Merkle tree and
	/// anchors the root in a Bitcoin transaction within ~24 hours.
	///
	/// If a proof record already exists for this CID the stored record is
	/// returned without a new network round-trip (idempotent).
	pub fn anchor_cid(&self, cid: &str) -> Result<AnchorRecord, ProvenanceError> {
		if let Some(existing) = self.load_record(cid)? {
			return Ok(existing);
		}

		let raw = decode_cid_bytes(cid)?;
		let endpoint = format!("{}/digest", self.calendar_base);

		let response = self
			.http
			.post(&endpoint)
			.header(CONTENT_TYPE, "application/octet-stream")
			.body(raw.to_vec())
			.send()
			.map_err(|e| ProvenanceError::Network(e.to_string()))?;

		if !response.status().is_success() {
			let code = response.status();
			let body = response.text().unwrap_or_default();
			return Err(ProvenanceError::Network(format!(
				"OTS calendar returned {code}: {body}"
			)));
		}

		let ots_bytes = response
			.bytes()
			.map_err(|e| ProvenanceError::Network(e.to_string()))?;

		let record = AnchorRecord {
			cid: cid.to_string(),
			submitted_at_ms: now_ms(),
			ots_proof_hex: hex_encode(&ots_bytes),
		};

		self.save_record(&record)?;
		Ok(record)
	}

	/// Load the anchor record for a CID from local storage.
	///
	/// Returns `Ok(None)` if no proof has been stored for this CID yet.
	pub fn load_record(&self, cid: &str) -> Result<Option<AnchorRecord>, ProvenanceError> {
		let path = self.record_path(cid);
		if !path.exists() {
			return Ok(None);
		}
		let json = fs::read_to_string(&path)?;
		let record: AnchorRecord = serde_json::from_str(&json).map_err(|e| {
			ProvenanceError::Io(io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
		})?;
		Ok(Some(record))
	}

	/// Persist an anchor record to local storage.
	pub fn save_record(&self, record: &AnchorRecord) -> Result<(), ProvenanceError> {
		let path = self.record_path(&record.cid);
		let json = serde_json::to_string_pretty(record).map_err(|e| {
			ProvenanceError::Io(io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
		})?;
		fs::write(path, json)?;
		Ok(())
	}

	/// Return all anchor records stored in this provenance store.
	pub fn list_records(&self) -> Result<Vec<AnchorRecord>, ProvenanceError> {
		let mut records = Vec::new();
		for entry in fs::read_dir(&self.proofs_dir)? {
			let entry = entry?;
			let path = entry.path();
			if path.extension().and_then(|s| s.to_str()) == Some("json") {
				if let Ok(json) = fs::read_to_string(&path) {
					if let Ok(record) = serde_json::from_str::<AnchorRecord>(&json) {
						records.push(record);
					}
				}
			}
		}
		Ok(records)
	}

	fn record_path(&self, cid: &str) -> PathBuf {
		self.proofs_dir.join(format!("{cid}.json"))
	}
}

/// Decode a 64-char blake3 hex CID into 32 raw bytes.
///
/// These are the bytes submitted verbatim to the OTS calendar's `/digest`
/// endpoint.
///
/// Returns `Err(ProvenanceError::InvalidCid)` if the string is not exactly
/// 64 lowercase hex characters.
pub fn decode_cid_bytes(cid_hex: &str) -> Result<[u8; 32], ProvenanceError> {
	if cid_hex.len() != 64 {
		return Err(ProvenanceError::InvalidCid(cid_hex.to_string()));
	}
	let mut out = [0u8; 32];
	for (i, byte) in out.iter_mut().enumerate() {
		let pair = &cid_hex[i * 2..i * 2 + 2];
		*byte = u8::from_str_radix(pair, 16)
			.map_err(|_| ProvenanceError::InvalidCid(cid_hex.to_string()))?;
	}
	Ok(out)
}

/// Detect whether an OTS proof blob contains a Bitcoin block attestation.
///
/// Returns `AnchorStatus::Confirmed` if the raw bytes contain the 8-byte
/// Bitcoin attestation tag `[0x05, 0x88, 0x96, 0x0d, 0x73, 0xd7, 0x19, 0x16]`.
/// Otherwise returns `AnchorStatus::Pending`.
///
/// This is an offline, network-free check suitable for display in the UI.
#[must_use]
pub fn parse_ots_status(ots_bytes: &[u8]) -> AnchorStatus {
	if ots_bytes
		.windows(BITCOIN_ATTESTATION_TAG.len())
		.any(|w| w == BITCOIN_ATTESTATION_TAG)
	{
		AnchorStatus::Confirmed
	} else {
		AnchorStatus::Pending
	}
}

fn now_ms() -> u128 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("system time before epoch")
		.as_millis()
}

fn hex_encode(bytes: &[u8]) -> String {
	bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn decode_cid_bytes_all_zeros() {
		let hex = "0".repeat(64);
		let bytes = decode_cid_bytes(&hex).unwrap();
		assert_eq!(bytes, [0u8; 32]);
	}

	#[test]
	fn decode_cid_bytes_wrong_length() {
		assert!(decode_cid_bytes("abc").is_err());
		assert!(decode_cid_bytes(&"ff".repeat(33)).is_err());
	}

	#[test]
	fn decode_cid_bytes_invalid_hex_chars() {
		let invalid = "g".repeat(64); // 'g' is not hex
		assert!(decode_cid_bytes(&invalid).is_err());
	}

	#[test]
	fn decode_cid_bytes_roundtrip() {
		let original: [u8; 32] = [
			0xde, 0xad, 0xbe, 0xef, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09,
			0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
			0x18, 0x19, 0x1a, 0x1b,
		];
		let hex = hex_encode(&original);
		assert_eq!(decode_cid_bytes(&hex).unwrap(), original);
	}

	#[test]
	fn parse_ots_status_pending_for_empty() {
		assert_eq!(parse_ots_status(&[]), AnchorStatus::Pending);
	}

	#[test]
	fn parse_ots_status_pending_for_random_bytes() {
		assert_eq!(parse_ots_status(&[0x00, 0x01, 0x02, 0xff]), AnchorStatus::Pending);
	}

	#[test]
	fn parse_ots_status_confirmed_when_bitcoin_tag_present() {
		let mut proof = vec![0x00u8; 20];
		proof.extend_from_slice(BITCOIN_ATTESTATION_TAG);
		proof.extend_from_slice(&[0x01, 0x02, 0x03]);
		assert_eq!(parse_ots_status(&proof), AnchorStatus::Confirmed);
	}

	#[test]
	fn anchor_record_json_roundtrip() {
		let record = AnchorRecord {
			cid: "0".repeat(64),
			submitted_at_ms: 1_000_000,
			ots_proof_hex: "deadbeef".to_string(),
		};
		let json = serde_json::to_string(&record).unwrap();
		let decoded: AnchorRecord = serde_json::from_str(&json).unwrap();
		assert_eq!(decoded.cid, record.cid);
		assert_eq!(decoded.submitted_at_ms, record.submitted_at_ms);
		assert_eq!(decoded.ots_proof_hex, record.ots_proof_hex);
	}

	#[test]
	fn anchor_record_ots_proof_bytes_decodes_hex() {
		let record = AnchorRecord {
			cid: "0".repeat(64),
			submitted_at_ms: 0,
			ots_proof_hex: "deadbeef".to_string(),
		};
		assert_eq!(record.ots_proof_bytes(), vec![0xde, 0xad, 0xbe, 0xef]);
	}

	#[test]
	fn anchor_record_status_uses_parse_ots_status() {
		let mut confirmed_proof = vec![0x00u8; 4];
		confirmed_proof.extend_from_slice(BITCOIN_ATTESTATION_TAG);
		let record = AnchorRecord {
			cid: "0".repeat(64),
			submitted_at_ms: 0,
			ots_proof_hex: hex_encode(&confirmed_proof),
		};
		assert_eq!(record.status(), AnchorStatus::Confirmed);
	}
}
