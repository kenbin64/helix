//! # helix-identity
//!
//! Silent Ed25519 keypair generation and storage. Owns the SPARK substrate
//! (rank 1 of the 7-layer helix).
//!
//! Per `decisions/0001-v01-scope.md`: at v0.1 there is no login, no email, no
//! account screen. The first time HELIX opens, an Ed25519 keypair and a
//! random 32-byte `cid_salt` are generated and persisted to `identity.json`
//! inside the vault directory. The user never sees a "create account" UI.
//!
//! **Key-at-rest encryption** (via `age`) is deferred to the same pass as the
//! SQLite/SQLCipher ledger migration. The JSON file is stored unencrypted for
//! the v0.1 text-file-backend phase.
//!
//! **Not included at v0.1:** Shamir shards, age-tier ceremonies, mDL
//! verification. Those are v0.2 / v0.3.

#![doc(html_root_url = "https://docs.rs/helix-identity/0.1.0")]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Persisted form (on-disk JSON in the vault)
// ---------------------------------------------------------------------------

/// Wire format stored in `<vault>/identity.json`.
///
/// Both fields are lowercase hex strings (64 hex chars = 32 bytes each).
#[derive(Serialize, Deserialize)]
struct StoredIdentity {
    /// Ed25519 signing key bytes (32 bytes) hex-encoded.
    signing_key_hex: String,
    /// Per-vault CID salt (32 bytes) hex-encoded.
    cid_salt_hex: String,
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// HELIX vault identity — the SPARK substrate.
///
/// Holds the Ed25519 signing keypair and the per-vault `cid_salt` used to
/// compute salted content identifiers (§3.2 of ARCHITECTURE.md).
pub struct HelixIdentity {
    signing_key: SigningKey,
    cid_salt: [u8; 32],
}

impl HelixIdentity {
    /// Load an existing identity from `vault_root`, or silently create one.
    ///
    /// - If `<vault_root>/identity.json` exists it is deserialized and
    ///   returned without any I/O beyond the file read.
    /// - Otherwise a fresh Ed25519 keypair and `cid_salt` are generated using
    ///   the OS CSPRNG, persisted, and returned.
    ///
    /// The vault directory is created if it does not exist.
    pub fn load_or_create(vault_root: &Path) -> io::Result<Self> {
        let path = identity_path(vault_root);
        if path.exists() {
            let data = fs::read_to_string(&path)?;
            let stored: StoredIdentity = serde_json::from_str(&data)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let signing_bytes = hex_to_bytes32(&stored.signing_key_hex)?;
            let cid_salt = hex_to_bytes32(&stored.cid_salt_hex)?;
            Ok(Self {
                signing_key: SigningKey::from_bytes(&signing_bytes),
                cid_salt,
            })
        } else {
            fs::create_dir_all(vault_root)?;
            let mut rng = OsRng;
            let signing_key = SigningKey::generate(&mut rng);
            let mut cid_salt = [0u8; 32];
            rng.fill_bytes(&mut cid_salt);
            let identity = Self { signing_key, cid_salt };
            identity.save(&path)?;
            Ok(identity)
        }
    }

    /// Portable `helix:<26-char-base32>` handle derived from the public key.
    ///
    /// The 26-char body is the RFC 4648 base32 (lowercase, no padding) of the
    /// first 16 bytes of the Ed25519 verifying key. 16 bytes × 8 bits / 5
    /// bits-per-char = 25.6 → 26 chars.
    #[must_use]
    pub fn handle(&self) -> String {
        let pubkey_bytes = self.signing_key.verifying_key().to_bytes();
        let body = base32_26(&pubkey_bytes);
        format!("helix:{body}")
    }

    /// Ed25519 verifying (public) key bytes — 32 bytes.
    #[must_use]
    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    /// Per-vault CID salt used to compute salted content identifiers (§3.2).
    ///
    /// Pass this to [`helix_ledger::LocalLedger::open_with_salt`] so that all
    /// ledger entries are addressed with vault-private salted CIDs.
    #[must_use]
    pub fn cid_salt(&self) -> &[u8; 32] {
        &self.cid_salt
    }

    // -----------------------------------------------------------------------

    fn save(&self, path: &Path) -> io::Result<()> {
        let stored = StoredIdentity {
            signing_key_hex: bytes_to_hex(self.signing_key.as_bytes()),
            cid_salt_hex: bytes_to_hex(&self.cid_salt),
        };
        let json = serde_json::to_string_pretty(&stored)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn identity_path(vault_root: &Path) -> PathBuf {
    vault_root.join("identity.json")
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn hex_to_bytes32(hex: &str) -> io::Result<[u8; 32]> {
    if hex.len() != 64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("identity: expected 64-char hex, got {}", hex.len()),
        ));
    }
    let mut out = [0u8; 32];
    for (i, chunk) in hex.as_bytes().chunks(2).enumerate() {
        let hi = hex_nibble(chunk[0])?;
        let lo = hex_nibble(chunk[1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> io::Result<u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("identity: invalid hex char 0x{b:02x}"),
        )),
    }
}

/// Encode the first 16 bytes of `pubkey` as 26 lowercase RFC 4648 base32
/// chars (no padding).
///
/// 16 bytes = 128 bits; at 5 bits per base32 char that is 25.6 chars → 26
/// chars (last char encodes 3 bits, zero-padded to 5).
fn base32_26(pubkey: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let bytes = &pubkey[..16];
    let mut out = Vec::with_capacity(26);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in bytes {
        buf = (buf << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let idx = ((buf >> bits) & 0x1f) as usize;
            out.push(ALPHABET[idx]);
        }
    }
    // Flush remaining bits (3 bits remain: 128 mod 5 = 3).
    if bits > 0 {
        let idx = ((buf << (5 - bits)) & 0x1f) as usize;
        out.push(ALPHABET[idx]);
    }
    debug_assert_eq!(out.len(), 26, "base32_26: expected 26 chars");
    String::from_utf8(out).expect("base32 alphabet is ASCII")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn load_or_create_generates_fresh_identity() {
        let dir = tempdir();
        let id = HelixIdentity::load_or_create(&dir).unwrap();
        assert!(id.handle().starts_with("helix:"));
        assert_eq!(id.handle().len(), 32); // "helix:" (6) + 26 base32 chars
        assert_ne!(*id.cid_salt(), [0u8; 32]);
    }

    #[test]
    fn load_or_create_is_idempotent() {
        let dir = tempdir();
        let id1 = HelixIdentity::load_or_create(&dir).unwrap();
        let id2 = HelixIdentity::load_or_create(&dir).unwrap();
        assert_eq!(id1.handle(), id2.handle());
        assert_eq!(id1.cid_salt(), id2.cid_salt());
        assert_eq!(id1.verifying_key_bytes(), id2.verifying_key_bytes());
    }

    #[test]
    fn handle_is_26_base32_chars_after_prefix() {
        let dir = tempdir();
        let id = HelixIdentity::load_or_create(&dir).unwrap();
        let handle = id.handle();
        let body = handle.strip_prefix("helix:").unwrap();
        assert_eq!(body.len(), 26);
        assert!(body.chars().all(|c| c.is_ascii_lowercase() || ('2'..='7').contains(&c)));
    }

    #[test]
    fn different_vaults_have_different_salts() {
        let dir1 = tempdir();
        let dir2 = tempdir();
        let id1 = HelixIdentity::load_or_create(&dir1).unwrap();
        let id2 = HelixIdentity::load_or_create(&dir2).unwrap();
        // Extremely unlikely to collide; failure would be a CSPRNG bug.
        assert_ne!(id1.cid_salt(), id2.cid_salt());
    }

    #[test]
    fn different_vaults_have_different_handles() {
        let mut handles = HashSet::new();
        for _ in 0..5 {
            let dir = tempdir();
            let id = HelixIdentity::load_or_create(&dir).unwrap();
            handles.insert(id.handle());
        }
        assert_eq!(handles.len(), 5, "all handles should be distinct");
    }

    #[test]
    fn base32_26_produces_valid_chars() {
        let bytes = [0u8; 32];
        let s = base32_26(&bytes);
        assert_eq!(s.len(), 26);
        assert!(s.chars().all(|c| c.is_ascii_lowercase() || ('2'..='7').contains(&c)));
    }

    #[test]
    fn hex_round_trip() {
        let original = [0xde, 0xad, 0xbe, 0xef, 0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
                         12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];
        let hex = bytes_to_hex(&original);
        let decoded = hex_to_bytes32(&hex).unwrap();
        assert_eq!(original, decoded);
    }

    // Minimal temp-dir helper (avoids adding a test-only dep).
    fn tempdir() -> PathBuf {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let path = std::env::temp_dir()
            .join(format!("helix-identity-test-{nonce}-{}", rand_u32()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn rand_u32() -> u32 {
        let mut buf = [0u8; 4];
        OsRng.fill_bytes(&mut buf);
        u32::from_le_bytes(buf)
    }
}

