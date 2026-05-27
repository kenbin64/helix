//! # helix-ledger
//!
//! Local-first append-only ledger backed by **SQLite + FTS5** for full-text
//! search.  One `helix.db` file per vault; schema is created (or verified) on
//! every open.
//!
//! ### SQLCipher note
//! File-level encryption is supported via this crate's `sqlcipher` feature
//! flag (see `Cargo.toml`).  Enabling it requires **Strawberry Perl**
//! (<https://strawberryperl.com>) and **NASM** (<https://nasm.us>) to be
//! present on the build host; without them the crate compiles with plain
//! SQLite and the `PRAGMA key` step is omitted.  All public API and test
//! behaviour is identical in both modes; upgrading later is a one-line Cargo
//! feature change plus a database re-key.
//!
//! ### Legacy migration
//! Vaults that still contain `entries.log` / `connections.json` from the
//! previous text-file backend are automatically migrated into SQLite on first
//! open; the old files are renamed to `*.bak`.

#![doc(html_root_url = "https://docs.rs/helix-ledger/0.1.0")]

use std::collections::HashMap;
use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use helix_core::{IntegrityState, InvokedPointer, Pointer, TraversalMode};

const SKIP_DIRS: &[&str] = &[
	".git",
	".hg",
	".svn",
	"target",
	"node_modules",
	"dist",
	"build",
	".venv",
	"venv",
	"__pycache__",
];

const SKIP_FILE_EXTS: &[&str] = &[
	"exe", "dll", "so", "dylib", "a", "lib", "class", "jar", "zip", "7z", "rar", "gz", "bz2",
	"xz", "png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "mp3", "wav", "flac", "m4a", "mp4",
	"mov", "avi", "mkv", "pdf", "woff", "woff2", "ttf", "otf",
];

// ── Public types ──────────────────────────────────────────────────────────────

/// GUI-visible connection status for a platform account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionStatus {
	/// No valid token on file (default).
	#[default]
	Disconnected,
	/// Token present and within expiry window.
	Connected,
	/// OAuth flow or credential validation is in progress.
	Connecting,
	/// User has explicitly blacklisted this platform.
	Blacklisted,
}

/// Persisted connection record for one platform account.
///
/// Stored as a JSON blob in the `connections` table, keyed by
/// `platform:handle`.  Upserted on each successful authentication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionRecord {
	/// Platform identifier, e.g. `"bluesky"` or `"mastodon"`.
	pub platform: String,
	/// Account handle on the platform (may include `@instance` for Mastodon).
	pub handle: String,
	/// Decentralised identifier or instance domain.
	pub did: String,
	/// Short-lived access token / access JWT.
	pub access_jwt: String,
	/// Long-lived refresh token, if the platform issues one.
	pub refresh_jwt: Option<String>,
	/// Milliseconds since unix epoch when the access token expires.
	pub expires_at_ms: i64,
	/// Milliseconds since unix epoch when this record was last written.
	pub updated_at_ms: i64,
	/// GUI display status — not used by the publish pipeline.
	#[serde(default)]
	pub status: ConnectionStatus,
}

/// One append-only record in the local HELIX ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
	/// Milliseconds since unix epoch when this entry was ingested.
	pub timestamp_ms: u128,
	/// Content address of ingested payload (`blake3` hex).
	pub cid: String,
	/// Source path or source identifier.
	pub source: String,
	/// Full text payload used by local search.
	pub text: String,
}

/// Search result returned from [`LocalLedger::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
	/// Matching entry content id.
	pub cid: String,
	/// Original source path or source identifier.
	pub source: String,
	/// Snippet extracted from matching text.
	pub snippet: String,
	/// Number of exact (case-insensitive) substring match occurrences.
	pub matches: usize,
}

// ── LocalLedger ───────────────────────────────────────────────────────────────

/// Local ledger backed by a SQLite + FTS5 database (`helix.db`).
///
/// Construct with [`LocalLedger::open`] or [`LocalLedger::open_with_salt`].
/// `rusqlite::Connection` is not `Clone`, so neither is `LocalLedger`.
pub struct LocalLedger {
	root: PathBuf,
	conn: Connection,
	/// Per-vault salt used when computing salted blake3 CIDs (§3.2).
	cid_salt: [u8; 32],
	/// Ephemeral search projection: y_prefix → recent x values (most-recent first).
	/// Rebuilt from SQLite on open; never persisted. Always rebuildable from `points`.
	hot: Mutex<HashMap<String, VecDeque<String>>>,
	/// Max entries per prefix bucket in the hot manifold.
	hot_cap: usize,
}

impl fmt::Debug for LocalLedger {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("LocalLedger")
			.field("root", &self.root)
			.finish_non_exhaustive()
	}
}

impl LocalLedger {
	/// Open or create a local ledger rooted at `root`.
	///
	/// CIDs are computed without a salt (all-zero salt).  Suitable for the
	/// test suite and for commands that do not load a vault identity.  For
	/// production use, prefer [`LocalLedger::open_with_salt`].
	pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
		Self::open_with_salt(root, [0u8; 32])
	}

	/// Open or create a local ledger rooted at `root`, using `cid_salt` for
	/// all subsequent CID computations.
	///
	/// Pass `identity.cid_salt()` here so that ledger entries are
	/// vault-private (§3.2 of ARCHITECTURE.md).
	///
	/// On first open of a legacy vault, `entries.log` and `connections.json`
	/// are migrated into SQLite and renamed to `*.bak`.
	pub fn open_with_salt(root: impl Into<PathBuf>, cid_salt: [u8; 32]) -> io::Result<Self> {
		let root = root.into();
		fs::create_dir_all(&root)?;

		let db_path = root.join("helix.db");
		let conn = Connection::open(&db_path).map_err(db_err)?;

		// ── SQLCipher key (no-op without the `sqlcipher` feature) ───────────
		// Activate with: cargo build --features sqlcipher
		// Requires Strawberry Perl + NASM on the build host.
		#[cfg(feature = "sqlcipher")]
		{
			let key_hex: String = cid_salt.iter().map(|b| format!("{b:02x}")).collect();
			conn.execute_batch(&format!("PRAGMA key = \"x'{key_hex}'\";"))
				.map_err(db_err)?;
		}

		conn.execute_batch(
			"PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; \
			 PRAGMA cache_size = -65536; PRAGMA mmap_size = 134217728;",
		).map_err(db_err)?;

		create_schema(&conn)?;

		let ledger = Self {
			root,
			conn,
			cid_salt,
			hot: Mutex::new(HashMap::new()),
			hot_cap: 10_000,
		};

		// ── Legacy migration: entries.log ────────────────────────────────────
		{
			let log_path = ledger.root.join("entries.log");
			if log_path.exists() {
				let data = fs::read_to_string(&log_path)?;
				for line in data.lines() {
					if line.trim().is_empty() {
						continue;
					}
					if let Some(e) = parse_legacy_line(line) {
						ledger.conn.execute(
							"INSERT OR IGNORE INTO content (x, z) VALUES (?1, ?2)",
							params![&e.cid, &e.text],
						).map_err(db_err)?;
						ledger.conn.execute(
							"INSERT INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
							params![e.timestamp_ms as i64, &e.source, &e.cid],
						).map_err(db_err)?;
					}
				}
				fs::rename(&log_path, ledger.root.join("entries.log.bak"))?;
			}
		}

		// ── Legacy migration: connections.json ───────────────────────────────
		{
			let json_path = ledger.root.join("connections.json");
			if json_path.exists() {
				let data = fs::read_to_string(&json_path)?;
				let map: HashMap<String, ConnectionRecord> =
					serde_json::from_str(&data).unwrap_or_default();
				for rec in map.values() {
					ledger.save_connection(rec)?;
				}
				fs::rename(&json_path, ledger.root.join("connections.json.bak"))?;
			}
		}

		ledger.rebuild_hot();

		Ok(ledger)
	}

	/// Return root directory used by this ledger.
	#[must_use]
	pub fn root(&self) -> &Path {
		&self.root
	}

	/// Return the per-vault CID salt used by this ledger instance.
	///
	/// Pass this to [`helix_publish::compute_huid`] when recording a
	/// HUID for a newly published entry.
	#[must_use]
	pub fn cid_salt(&self) -> &[u8; 32] {
		&self.cid_salt
	}

	/// Ingest raw text from a source label into the manifold.
	///
	/// Two-phase write: `z` is stored once in `content` (deduplicated by `x`);
	/// the `(y → x)` pointer is appended to `points`.  Ingesting the same text
	/// from a hundred different sources creates one content row and one pointer
	/// row per source — no duplication of `z`.
	pub fn ingest_text(&self, source: impl Into<String>, text: impl Into<String>) -> io::Result<LedgerEntry> {
		let source       = source.into();
		let text         = text.into();
		let timestamp_ms = now_ms();
		let mut hasher   = blake3::Hasher::new();
		hasher.update(&self.cid_salt);
		hasher.update(text.as_bytes());
		let cid = hasher.finalize().to_hex().to_string();
		self.conn.execute(
			"INSERT OR IGNORE INTO content (x, z) VALUES (?1, ?2)",
			params![&cid, &text],
		).map_err(db_err)?;
		self.conn.execute(
			"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
			params![timestamp_ms as i64, &source, &cid],
		).map_err(db_err)?;
		self.hot_push(&source, &cid);
		Ok(LedgerEntry { timestamp_ms, cid, source, text })
	}

	/// Ingest a single file into the ledger as text.
	pub fn ingest_file(&self, path: impl AsRef<Path>) -> io::Result<LedgerEntry> {
		let path = path.as_ref();
		if should_skip_file_path(path) {
			return Err(io::Error::new(
				io::ErrorKind::InvalidInput,
				format!("filtered file type: {}", path.display()),
			));
		}
		let bytes = fs::read(path)?;
		if looks_binary(&bytes) {
			return Err(io::Error::new(
				io::ErrorKind::InvalidData,
				format!("binary content skipped: {}", path.display()),
			));
		}
		let text = String::from_utf8_lossy(&bytes).into_owned();
		self.ingest_text(path.display().to_string(), text)
	}

	/// Ingest one file or every file recursively under a directory.
	pub fn ingest_path(&self, path: impl AsRef<Path>) -> io::Result<Vec<LedgerEntry>> {
		let path = path.as_ref();
		if path.is_file() {
			return self.ingest_file(path).map(|e| vec![e]);
		}
		if !path.is_dir() {
			return Err(io::Error::new(
				io::ErrorKind::NotFound,
				format!("path not found: {}", path.display()),
			));
		}

		let mut entries = Vec::new();
		let mut stack = vec![path.to_path_buf()];
		while let Some(dir) = stack.pop() {
			for dir_entry in fs::read_dir(dir)? {
				let dir_entry = dir_entry?;
				let p = dir_entry.path();
				if p.is_dir() {
					if !should_skip_dir_path(&p) {
						stack.push(p);
					}
				} else if p.is_file() {
					match self.ingest_file(&p) {
						Ok(entry) => entries.push(entry),
						Err(_) => {
							// Keep ingestion robust for mixed files; unreadable files are skipped.
						}
					}
				}
			}
		}
		Ok(entries)
	}

	/// Return all currently stored entries, ordered by insertion sequence.
	///
	/// Joins `points` (pointer surface) with `content` (deduplicated z store)
	/// to reconstruct each [`LedgerEntry`].
	pub fn all_entries(&self) -> io::Result<Vec<LedgerEntry>> {
		let mut stmt = self.conn.prepare(
			"SELECT p.timestamp_ms, c.x, p.y, c.z \
			 FROM points p JOIN content c ON c.x = p.x \
			 ORDER BY p.id",
		).map_err(db_err)?;
		let entries = stmt
			.query_map([], |row| Ok(LedgerEntry {
				timestamp_ms: row.get::<_, i64>(0)? as u128,
				cid:          row.get(1)?,
				source:       row.get(2)?,
				text:         row.get(3)?,
			}))
			.map_err(db_err)?
			.collect::<Result<Vec<_>, _>>()
			.map_err(db_err)?;
		Ok(entries)
	}

	/// Search ingested text using FTS5, ranked by occurrence count.
	///
	/// FTS5 searches `z` (the observable) in `content_fts`.  Results are joined
	/// with `points` to produce one [`SearchHit`] per (content × source) pair —
	/// the same content referenced by multiple sources yields one hit per source.
	pub fn search(&self, query: &str, limit: usize) -> io::Result<Vec<SearchHit>> {
		let query_lc = query.to_lowercase();
		if query_lc.is_empty() {
			return Ok(Vec::new());
		}
		let fts_query = format!("\"{}\"", query.replace('"', ""));
		let mut stmt = self.conn.prepare(
			"SELECT c.x, p.y, c.z \
			 FROM content_fts \
			 JOIN content c ON c.rowid = content_fts.rowid \
			 JOIN points  p ON p.x     = c.x \
			 WHERE content_fts MATCH ?1 \
			 LIMIT ?2",
		).map_err(db_err)?;
		let rows = stmt.query_map(params![fts_query, limit as i64], |row| {
			Ok((
				row.get::<_, String>(0)?,
				row.get::<_, String>(1)?,
				row.get::<_, String>(2)?,
			))
		}).map_err(db_err)?;
		let mut hits = Vec::new();
		for row in rows {
			let (cid, source, text) = row.map_err(db_err)?;
			let text_lc   = text.to_lowercase();
			let source_lc = source.to_lowercase();
			let text_matches   = text_lc.match_indices(query_lc.as_str()).count();
			let source_matches = source_lc.match_indices(query_lc.as_str()).count();
			let matches        = (text_matches + source_matches).max(1);
			let snippet = if text_matches > 0 {
				make_snippet(&text, &query_lc)
			} else {
				format!("source={source} (matched source path/uri)")
			};
			hits.push(SearchHit { cid, source, snippet, matches });
		}
		hits.sort_by(|a, b| b.matches.cmp(&a.matches));
		Ok(hits)
	}

	/// FTS5 search with optional time-window and source-scope filters.
	///
	/// - `since_ms`  — lower bound in ms since epoch; pass `-1` for no filter.
	/// - `scope_prefix` — source URI prefix filter (e.g. `"social://bluesky"`);
	///   pass `""` for no filter.
	///
	/// Results are ranked by occurrence count, same as [`Self::search`].
	pub fn search_since(
		&self,
		query: &str,
		since_ms: i64,
		scope_prefix: &str,
		limit: usize,
	) -> io::Result<Vec<SearchHit>> {
		let query_lc = query.to_lowercase();
		if query_lc.is_empty() {
			return Ok(Vec::new());
		}
		let fts_query = format!("\"{}\"", query.replace('"', ""));
		// Build SQL dynamically to avoid FTS5 parameter-binding quirks with MATCH.
		// since_ms=-1 disables timestamp filter; empty scope_prefix disables source filter.
		let mut stmt = self.conn.prepare(
			"SELECT c.x, p.y, c.z \
			 FROM content_fts \
			 JOIN content c ON c.rowid = content_fts.rowid \
			 JOIN points  p ON p.x     = c.x \
			 WHERE content_fts MATCH ?1 \
			   AND (?2 < 0 OR p.timestamp_ms >= ?2) \
			   AND (?3 = '' OR p.y LIKE ?3 || '%') \
			 LIMIT ?4",
		).map_err(db_err)?;
		let rows = stmt.query_map(
			params![fts_query, since_ms, scope_prefix, limit as i64],
			|row| {
				Ok((
					row.get::<_, String>(0)?,
					row.get::<_, String>(1)?,
					row.get::<_, String>(2)?,
				))
			},
		).map_err(db_err)?;
		let mut hits = Vec::new();
		for row in rows {
			let (cid, source, text) = row.map_err(db_err)?;
			let text_lc   = text.to_lowercase();
			let source_lc = source.to_lowercase();
			let text_matches   = text_lc.match_indices(query_lc.as_str()).count();
			let source_matches = source_lc.match_indices(query_lc.as_str()).count();
			let matches        = (text_matches + source_matches).max(1);
			let snippet = if text_matches > 0 {
				make_snippet(&text, &query_lc)
			} else {
				format!("source={source} (matched source path/uri)")
			};
			hits.push(SearchHit { cid, source, snippet, matches });
		}
		hits.sort_by(|a, b| b.matches.cmp(&a.matches));
		Ok(hits)
	}

	/// Upsert a connection record into the `lenses` table.
	///
	/// Lens key is `"platform:handle"` (the y-axis address).  The z observable
	/// is the JSON-serialised [`ConnectionRecord`].
	pub fn save_connection(&self, rec: &ConnectionRecord) -> io::Result<()> {
		let y = format!("{}:{}", rec.platform, rec.handle);
		let z = serde_json::to_string(rec)
			.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
		self.conn.execute(
			"INSERT INTO lenses (y, z) VALUES (?1, ?2) \
			 ON CONFLICT(y) DO UPDATE SET z = excluded.z",
			params![y, z],
		).map_err(db_err)?;
		Ok(())
	}

	/// Retrieve a stored connection record by platform + handle, if present.
	pub fn get_connection(&self, platform: &str, handle: &str) -> io::Result<Option<ConnectionRecord>> {
		let y = format!("{platform}:{handle}");
		match self.conn.query_row(
			"SELECT z FROM lenses WHERE y = ?1",
			params![y],
			|row| row.get::<_, String>(0),
		) {
			Ok(z) => Ok(Some(
				serde_json::from_str(&z)
					.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
			)),
			Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
			Err(e) => Err(db_err(e)),
		}
	}

	/// Return all stored platform connection records.
	///
	/// Rows whose `z` cannot be parsed as [`ConnectionRecord`] are silently
	/// skipped (they may be whitelist/blacklist/vault-lock config entries).
	pub fn list_connections(&self) -> io::Result<Vec<ConnectionRecord>> {
		let mut stmt = self.conn.prepare(
			"SELECT z FROM lenses \
			 WHERE y NOT LIKE 'system://%' AND y NOT LIKE 'vault:%'",
		).map_err(db_err)?;
		let rows: Vec<ConnectionRecord> = stmt
			.query_map([], |row| row.get::<_, String>(0))
			.map_err(db_err)?
			.filter_map(|r| r.ok())
			.filter_map(|z| serde_json::from_str::<ConnectionRecord>(&z).ok())
			.collect();
		Ok(rows)
	}

	/// Read a raw value from the lenses table by key.
	///
	/// Used for system config entries (whitelist, blacklist, vault lock).
	pub fn get_config(&self, key: &str) -> io::Result<Option<String>> {
		match self.conn.query_row(
			"SELECT z FROM lenses WHERE y = ?1",
			params![key],
			|row| row.get::<_, String>(0),
		) {
			Ok(z) => Ok(Some(z)),
			Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
			Err(e) => Err(db_err(e)),
		}
	}

	/// Upsert a raw value into the lenses table by key.
	pub fn set_config(&self, key: &str, value: &str) -> io::Result<()> {
		self.conn.execute(
			"INSERT INTO lenses (y, z) VALUES (?1, ?2) \
			 ON CONFLICT(y) DO UPDATE SET z = excluded.z",
			params![key, value],
		).map_err(db_err)?;
		Ok(())
	}

	/// Return user-whitelisted local paths.  Empty means no whitelist stored.
	pub fn get_whitelist(&self) -> io::Result<Vec<String>> {
		Ok(self
			.get_config("system://config/whitelist")?
			.unwrap_or_default()
			.lines()
			.filter(|l| !l.trim().is_empty())
			.map(str::to_owned)
			.collect())
	}

	/// Persist user-whitelisted local paths (newline-separated).
	pub fn set_whitelist(&self, paths: &[String]) -> io::Result<()> {
		self.set_config("system://config/whitelist", &paths.join("\n"))
	}

	/// Return user-defined blacklist patterns.
	pub fn get_blacklist(&self) -> io::Result<Vec<String>> {
		Ok(self
			.get_config("system://config/blacklist")?
			.unwrap_or_default()
			.lines()
			.filter(|l| !l.trim().is_empty())
			.map(str::to_owned)
			.collect())
	}

	/// Persist user-defined blacklist patterns (newline-separated).
	pub fn set_blacklist(&self, patterns: &[String]) -> io::Result<()> {
		self.set_config("system://config/blacklist", &patterns.join("\n"))
	}

	/// Get all stored metadata for a node by CID (keys are short names like "tags", "notes").
	pub fn get_node_meta(&self, cid: &str) -> io::Result<HashMap<String, String>> {
		let prefix = format!("meta://node/{}/", cid);
		let mut stmt = self.conn.prepare(
			"SELECT y, z FROM lenses WHERE y LIKE ?1"
		).map_err(db_err)?;
		let rows = stmt.query_map(
			rusqlite::params![format!("{}%", prefix)],
			|row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
		).map_err(db_err)?;
		let mut map = HashMap::new();
		for row in rows {
			let (full_key, val) = row.map_err(db_err)?;
			let short = full_key.strip_prefix(&prefix).unwrap_or(&full_key).to_string();
			map.insert(short, val);
		}
		Ok(map)
	}

	/// Set a metadata key/value for a vault node.
	pub fn set_node_meta(&self, cid: &str, key: &str, value: &str) -> io::Result<()> {
		let full_key = format!("meta://node/{}/{}", cid, key);
		self.set_config(&full_key, value)
	}

	/// Returns `true` if vault UI lock is enabled.
	pub fn vault_lock_enabled(&self) -> bool {
		self.get_config("vault:lock_verifier")
			.ok()
			.flatten()
			.is_some()
	}

	/// Enable vault UI lock with a master password.
	///
	/// Derives a salt from blake3(timestamp || password) so no `rand` dep is
	/// needed.  Not a full crypto KDF — this is a UI-level lock.
	/// Full encryption requires enabling the `sqlcipher` feature.
	pub fn vault_set_lock(&self, password: &str) -> io::Result<()> {
		let ts_bytes = now_ms().to_le_bytes();
		let mut salt_hasher = blake3::Hasher::new();
		salt_hasher.update(&ts_bytes);
		salt_hasher.update(password.as_bytes());
		salt_hasher.update(b"helix-vault-salt-v1");
		let salt: [u8; 32] = *salt_hasher.finalize().as_bytes();
		let salt_hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
		let verifier = vault_derive_verifier(&salt, password);
		self.set_config("vault:lock_verifier", &format!("{salt_hex}:{verifier}"))
	}

	/// Verify a password against the stored vault lock verifier.
	///
	/// Returns `true` if no lock is set (vault is unlocked by default).
	pub fn vault_verify_password(&self, password: &str) -> bool {
		let Some(stored) = self.get_config("vault:lock_verifier").ok().flatten() else {
			return true;
		};
		let Some((salt_hex, expected)) = stored.split_once(':') else {
			return false;
		};
		let salt_bytes: Vec<u8> = (0..salt_hex.len())
			.step_by(2)
			.filter_map(|i| u8::from_str_radix(&salt_hex[i..i + 2], 16).ok())
			.collect();
		if salt_bytes.len() != 32 {
			return false;
		}
		let mut salt = [0u8; 32];
		salt.copy_from_slice(&salt_bytes);
		vault_derive_verifier(&salt, password) == expected
	}

	/// Remove the vault UI lock.
	pub fn vault_clear_lock(&self) -> io::Result<()> {
		self.conn
			.execute("DELETE FROM lenses WHERE y = 'vault:lock_verifier'", [])
			.map_err(db_err)?;
		Ok(())
	}

	/// Walk the manifold graph from an FTS5 activation seed.
	///
	/// Returns [`InvokedPointer`] objects — each pointer is fully self-aware
	/// during traversal: it carries its content `z`, its invoking `y[i]`,
	/// all sibling lenses `y[]`, a hop count, and a self-diagnosed integrity
	/// state.
	///
	/// # Modes
	/// - [`TraversalMode::Congregate`]: `z = x · y[]` — follow shared lenses
	///   inward.  Shared lenses activate neighbouring content nodes.
	/// - [`TraversalMode::Bloom`]: `z = x / y[]` — fan out through the
	///   y-namespace.  Seeds expand into all content within the same y-domain.
	pub fn traverse(
		&self,
		query: &str,
		depth: usize,
		mode: TraversalMode,
		limit: usize,
	) -> io::Result<Vec<InvokedPointer>> {
		if query.is_empty() {
			return Ok(Vec::new());
		}
		let fts_query = format!("\"{}\"", query.replace('"', ""));

		// Step 1: FTS5 seed — activated content nodes at hop 0
		let mut stmt = self.conn.prepare(
			"SELECT c.x, c.z \
			 FROM content_fts \
			 JOIN content c ON c.rowid = content_fts.rowid \
			 WHERE content_fts MATCH ?1 \
			 LIMIT ?2",
		).map_err(db_err)?;
		let seeds: Vec<(String, String)> = stmt
			.query_map(params![fts_query, limit as i64], |row| {
				Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
			})
			.map_err(db_err)?
			.collect::<Result<_, _>>()
			.map_err(db_err)?;

		if seeds.is_empty() {
			return Ok(Vec::new());
		}

		// activated: (x, z, hop)
		let mut activated: Vec<(String, String, usize)> =
			seeds.iter().map(|(x, z)| (x.clone(), z.clone(), 0)).collect();

		match mode {
			TraversalMode::Congregate => {
				// Single recursive CTE replaces the N+1 Rust loop.
				// Starts from FTS5-seeded x values, follows shared y-lenses
				// outward up to `depth` hops, deduplicates by x, orders by
				// minimum hop distance.
				let seed_list: Vec<String> =
					seeds.iter().map(|(x, _)| x.clone()).collect();
				let placeholders: String = seed_list
					.iter()
					.enumerate()
					.map(|(i, _)| format!("?{}", i + 1))
					.collect::<Vec<_>>()
					.join(", ");
				let sql = format!(
					"WITH RECURSIVE activated(x, hop) AS ( \
					    SELECT x, 0 FROM content WHERE x IN ({placeholders}) \
					    UNION \
					    SELECT p2.x, a.hop + 1 \
					    FROM activated a \
					    JOIN points p1 ON p1.x = a.x \
					    JOIN points p2 ON p2.y = p1.y AND p2.x != a.x \
					    WHERE a.hop < ?{depth_param} \
					) \
					SELECT c.x, c.z, MIN(a.hop) AS distance \
					FROM activated a \
					JOIN content c ON c.x = a.x \
					GROUP BY c.x \
					ORDER BY distance \
					LIMIT ?{limit_param}",
					placeholders = placeholders,
					depth_param = seed_list.len() + 1,
					limit_param = seed_list.len() + 2,
				);
				let mut stmt = self.conn.prepare(&sql).map_err(db_err)?;
				// Bind seed x values, then depth, then limit.
				let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = seed_list
					.iter()
					.map(|x| -> Box<dyn rusqlite::ToSql> { Box::new(x.clone()) })
					.collect();
				params_vec.push(Box::new(depth as i64));
				params_vec.push(Box::new(limit as i64));
				let param_refs: Vec<&dyn rusqlite::ToSql> =
					params_vec.iter().map(|b| b.as_ref()).collect();
				let cte_rows: Vec<(String, String, usize)> = stmt
					.query_map(param_refs.as_slice(), |row| {
						Ok((
							row.get::<_, String>(0)?,
							row.get::<_, String>(1)?,
							row.get::<_, i64>(2)? as usize,
						))
					})
					.map_err(db_err)?
					.collect::<Result<_, _>>()
					.map_err(db_err)?;
				activated = cte_rows;
			}
			TraversalMode::Bloom => {
				'bloom: for (seed_x, _, _) in activated.clone() {
					let mut y_stmt = self.conn.prepare(
						"SELECT DISTINCT y FROM points WHERE x = ?1",
					).map_err(db_err)?;
					let y_vals: Vec<String> = y_stmt
						.query_map(params![seed_x], |row| row.get::<_, String>(0))
						.map_err(db_err)?
						.collect::<Result<_, _>>()
						.map_err(db_err)?;

					for y_val in &y_vals {
						let prefix = y_namespace_prefix(y_val);
						let mut bloom_stmt = self.conn.prepare(
							"SELECT DISTINCT p.x, c.z \
							 FROM points p \
							 JOIN content c ON c.x = p.x \
							 WHERE p.y LIKE ?1",
						).map_err(db_err)?;
						let bloomed: Vec<(String, String)> = bloom_stmt
							.query_map(params![format!("{prefix}%")], |row| {
								Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
							})
							.map_err(db_err)?
							.collect::<Result<_, _>>()
							.map_err(db_err)?;
						for (bx, bz) in bloomed {
							if !activated.iter().any(|(ax, _, _)| *ax == bx) {
								activated.push((bx, bz, 1));
							}
							if activated.len() >= limit {
								break 'bloom;
							}
						}
					}
				}
			}
		}

		// Step 3: build InvokedPointer for each activated (x, z, hop)
		let mut result = Vec::new();
		for (x, z, hop) in activated.iter().take(limit) {
			// Invoking y: most recent pointer to x
			let y_invoked = self
				.conn
				.query_row(
					"SELECT y FROM points WHERE x = ?1 ORDER BY timestamp_ms DESC LIMIT 1",
					params![x],
					|row| row.get::<_, String>(0),
				)
				.unwrap_or_else(|_| x.clone());

			// Full y[]: all dormant pointers for this x
			let mut pot_stmt = self.conn.prepare(
				"SELECT y, x FROM points WHERE x = ?1",
			).map_err(db_err)?;
			let y_potential: Vec<Pointer> = pot_stmt
				.query_map(params![x], |row| {
					Ok(Pointer::new(
						row.get::<_, String>(0)?,
						row.get::<_, String>(1)?,
					))
				})
				.map_err(db_err)?
				.collect::<Result<_, _>>()
				.map_err(db_err)?;

			// Self-healing integrity: blake3(salt || z) should equal x
			let integrity = {
				let mut hasher = blake3::Hasher::new();
				hasher.update(&self.cid_salt);
				hasher.update(z.as_bytes());
				let actual = hasher.finalize().to_hex().to_string();
				if actual == *x {
					IntegrityState::Valid
				} else {
					IntegrityState::Corrupted { expected_x: actual }
				}
			};

			result.push(InvokedPointer {
				y_invoked,
				x: x.clone(),
				z: z.clone(),
				y_potential,
				hop: *hop,
				integrity,
			});
		}

		result.sort_by_key(|ip| ip.hop);

		// Promote traversed nodes into hot manifold (cold → hot path).
		for ip in &result {
			self.hot_push(&ip.y_invoked, &ip.x);
		}

		Ok(result)
	}
	/// Return all pointer rows newer than `since_ms`, for delta sync.
	///
	/// Returns `(y, x, timestamp_ms)` tuples ordered by timestamp ascending.
	/// Pass `0` to get all rows (full sync).
	pub fn manifest_since(&self, since_ms: i64) -> io::Result<Vec<(String, String, i64)>> {
		let mut stmt = self.conn.prepare(
			"SELECT y, x, timestamp_ms FROM points WHERE timestamp_ms > ?1 ORDER BY timestamp_ms",
		).map_err(db_err)?;
		let rows = stmt
			.query_map(params![since_ms], |row| {
				Ok((
					row.get::<_, String>(0)?,
					row.get::<_, String>(1)?,
					row.get::<_, i64>(2)?,
				))
			})
			.map_err(db_err)?
			.collect::<Result<_, _>>()
			.map_err(db_err)?;
		Ok(rows)
	}

	/// Return content rows for the given x (CID) list, for delta sync.
	///
	/// Only returns rows whose x is present in `content` — unknown CIDs are
	/// silently omitted.
	pub fn content_for_xs(&self, xs: &[String]) -> io::Result<Vec<(String, String)>> {
		if xs.is_empty() {
			return Ok(Vec::new());
		}
		let placeholders: String = (1..=xs.len())
			.map(|i| format!("?{i}"))
			.collect::<Vec<_>>()
			.join(", ");
		let sql = format!("SELECT x, z FROM content WHERE x IN ({placeholders})");
		let mut stmt = self.conn.prepare(&sql).map_err(db_err)?;
		let params_vec: Vec<&dyn rusqlite::ToSql> =
			xs.iter().map(|x| x as &dyn rusqlite::ToSql).collect();
		let rows = stmt
			.query_map(params_vec.as_slice(), |row| {
				Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
			})
			.map_err(db_err)?
			.collect::<Result<_, _>>()
			.map_err(db_err)?;
		Ok(rows)
	}

	/// Apply a received sync payload: insert content rows then pointer rows.
	///
	/// Uses `INSERT OR IGNORE` throughout — both content and points tables
	/// deduplicate by their unique constraints, so this is idempotent and
	/// safe to replay.  Also cascades new pointers into the hot manifold.
	///
	/// Returns the number of new pointer rows actually inserted.
	pub fn apply_sync_delta(
		&self,
		rows: &[(i64, String, String)],   // (timestamp_ms, y, x)
		content: &[(String, String)],     // (x, z)
	) -> io::Result<usize> {
		for (x, z) in content {
			self.conn.execute(
				"INSERT OR IGNORE INTO content (x, z) VALUES (?1, ?2)",
				params![x, z],
			).map_err(db_err)?;
		}
		let mut accepted = 0usize;
		for (ts, y, x) in rows {
			let n = self.conn.execute(
				"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
				params![ts, y, x],
			).map_err(db_err)?;
			accepted += n;
			if n > 0 {
				self.hot_push(y, x);
			}
		}
		Ok(accepted)
	}

	/// O(1) search: return up to `limit` x values most recently seen under `y_prefix`.
	///
	/// Queries the ephemeral hot manifold — no SQLite round-trip.  Falls back to
	/// an empty vec if the prefix has not been warmed yet (cold start before
	/// `rebuild_hot` completes or an unseen prefix).
	pub fn hot_search(&self, y_prefix: &str, limit: usize) -> Vec<String> {
		let hot = self.hot.lock().expect("hot manifold poisoned");
		hot.get(y_prefix)
			.map(|dq| dq.iter().take(limit).cloned().collect())
			.unwrap_or_default()
	}

	/// Cascade `x` into the hot manifold at every y-namespace prefix level.
	///
	/// For `y = "social://bluesky/alice/post/abc"` this pushes `x` into:
	/// `"social://bluesky/alice/post/"`, `"social://bluesky/alice/"`,
	/// `"social://bluesky/"`, `"social:"`.
	/// Cost: O(namespace_depth) ≤ 5 per ingest.
	fn hot_push(&self, y: &str, x: &str) {
		let mut hot = self.hot.lock().expect("hot manifold poisoned");
		let mut cursor = y.to_string();
		loop {
			let prefix = y_namespace_prefix(&cursor);
			let bucket = hot.entry(prefix.clone()).or_insert_with(VecDeque::new);
			// Skip if x is already the front (duplicate ingest guard).
			if bucket.front().map(|f| f.as_str()) != Some(x) {
				bucket.push_front(x.to_string());
				if bucket.len() > self.hot_cap {
					bucket.pop_back();
				}
			}
			if prefix == cursor || prefix.is_empty() {
				break;
			}
			cursor = prefix;
		}
	}

	/// Rebuild the hot manifold from the most recent 50 000 pointer rows.
	///
	/// Called once at ledger open.  Always safe to call again — it simply
	/// replaces the in-memory projection with a fresh replay from the
	/// immutable `points` table.
	fn rebuild_hot(&self) {
		let rows: Vec<(String, String)> = {
			let mut stmt = match self.conn.prepare(
				"SELECT y, x FROM points ORDER BY timestamp_ms DESC LIMIT 50000",
			) {
				Ok(s) => s,
				Err(_) => return,
			};
			stmt.query_map([], |row| {
				Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
			})
			.and_then(|mapped| mapped.collect::<Result<Vec<_>, _>>())
			.unwrap_or_default()
		};
		// Clear current projection before replay.
		{
			let mut hot = self.hot.lock().expect("hot manifold poisoned");
			hot.clear();
		}
		// Rows come newest-first; push in order so newest lands at front.
		for (y, x) in rows {
			self.hot_push(&y, &x);
		}
	}
}

/// Extract the y-namespace prefix used for Bloom expansion.
///
/// - `"scheme://authority/path/file"` → `"scheme://authority/path/"`
/// - `"scheme:local-value"` → `"scheme:"`
fn y_namespace_prefix(y: &str) -> String {
	let scheme_end = y.find("://").map(|i| i + 3).unwrap_or(0);
	let path = &y[scheme_end..];
	if let Some(slash_pos) = path.rfind('/') {
		format!("{}/", &y[..scheme_end + slash_pos])
	} else if let Some(colon_pos) = y.find(':') {
		y[..=colon_pos].to_string()
	} else {
		y.to_string()
	}
}

fn create_schema(conn: &Connection) -> io::Result<()> {
	conn.execute_batch(
		// Content surface: x → z  (deduplicated, content-addressable).
		// z is stored exactly once per unique CID (x).  Identical text from any
		// number of sources occupies a single row here — no duplication.
		"CREATE TABLE IF NOT EXISTS content (
		    x  TEXT PRIMARY KEY,
		    z  TEXT NOT NULL
		 );
		 CREATE VIRTUAL TABLE IF NOT EXISTS content_fts USING fts5(
		     z, content=content, content_rowid=rowid
		 );
		 CREATE TRIGGER IF NOT EXISTS content_ai AFTER INSERT ON content BEGIN
		     INSERT INTO content_fts(rowid, z) VALUES (new.rowid, new.z);
		 END;
		 CREATE TRIGGER IF NOT EXISTS content_au AFTER UPDATE ON content BEGIN
		     INSERT INTO content_fts(content_fts, rowid, z) VALUES ('delete', old.rowid, old.z);
		     INSERT INTO content_fts(rowid, z) VALUES (new.rowid, new.z);
		 END;
		 CREATE TRIGGER IF NOT EXISTS content_ad AFTER DELETE ON content BEGIN
		     INSERT INTO content_fts(content_fts, rowid, z) VALUES ('delete', old.rowid, old.z);
		 END;
		 -- Pointer surface: (y → x) — a million lenses can point to one content row.
		 CREATE TABLE IF NOT EXISTS points (
		     id           INTEGER PRIMARY KEY,
		     timestamp_ms INTEGER NOT NULL,
		     y            TEXT    NOT NULL,
		     x            TEXT    NOT NULL
		 );
		 -- Mutable lens table: platform credentials and connection state.
		 CREATE TABLE IF NOT EXISTS lenses (
		     y  TEXT PRIMARY KEY,
		     z  TEXT NOT NULL
		 );
		 -- Indexes for O(log n) pointer lookups and (y,x) deduplication.
		 CREATE UNIQUE INDEX IF NOT EXISTS points_yx ON points(y, x);
		 CREATE INDEX        IF NOT EXISTS points_y  ON points(y);
		 CREATE INDEX        IF NOT EXISTS points_x  ON points(x);"
	).map_err(db_err)
}

fn db_err(e: rusqlite::Error) -> io::Error {
	io::Error::new(io::ErrorKind::Other, e.to_string())
}

fn now_ms() -> u128 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("system time before unix epoch")
		.as_millis()
}

/// Parse one line from a legacy `entries.log` (tab-separated, backslash-escaped).
fn parse_legacy_line(line: &str) -> Option<LedgerEntry> {
	let mut parts = line.splitn(4, '\t');
	let ts     = parts.next()?.parse::<u128>().ok()?;
	let cid    = legacy_unescape(parts.next()?);
	let source = legacy_unescape(parts.next()?);
	let text   = legacy_unescape(parts.next()?);
	Some(LedgerEntry { timestamp_ms: ts, cid, source, text })
}

fn legacy_unescape(input: &str) -> String {
	let mut out = String::new();
	let mut chars = input.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next() {
			Some('t')  => out.push('\t'),
			Some('n')  => out.push('\n'),
			Some('r')  => out.push('\r'),
			Some('\\') => out.push('\\'),
			Some(other) => { out.push('\\'); out.push(other); }
			None => out.push('\\'),
		}
	}
	out
}

fn should_skip_dir_path(path: &Path) -> bool {
	let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
		return false;
	};
	if name.starts_with(".helix") {
		return true;
	}
	SKIP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(name))
}

fn should_skip_file_path(path: &Path) -> bool {
	path
		.extension()
		.and_then(|ext| ext.to_str())
		.map(|ext| SKIP_FILE_EXTS.iter().any(|x| x.eq_ignore_ascii_case(ext)))
		.unwrap_or(false)
}

fn looks_binary(bytes: &[u8]) -> bool {
	if bytes.is_empty() {
		return false;
	}
	let sample_len = bytes.len().min(4096);
	let sample = &bytes[..sample_len];
	if sample.contains(&0) {
		return true;
	}
	let suspicious = sample
		.iter()
		.filter(|&&b| b < 0x09 || (b > 0x0D && b < 0x20))
		.count();
	// A small threshold catches binary blobs while keeping normal UTF-8 text.
	(suspicious as f32) / (sample_len as f32) > 0.15
}

fn make_snippet(text: &str, query_lc: &str) -> String {
	let text_lc = text.to_lowercase();
	if let Some(i) = text_lc.find(query_lc) {
		let start = clamp_to_char_boundary(text, i.saturating_sub(40));
		let end = clamp_to_char_boundary(text, (i + query_lc.len() + 40).min(text.len()));
		return text[start..end].replace('\n', " ");
	}
	text.chars().take(80).collect()
}

fn clamp_to_char_boundary(s: &str, idx: usize) -> usize {
	let mut i = idx.min(s.len());
	while i > 0 && !s.is_char_boundary(i) {
		i -= 1;
	}
	i
}

/// Derive a vault lock verifier string: blake3(salt || "vault-lock-v1" || password).
fn vault_derive_verifier(salt: &[u8; 32], password: &str) -> String {
	let mut hasher = blake3::Hasher::new();
	hasher.update(salt);
	hasher.update(b"vault-lock-v1");
	hasher.update(password.as_bytes());
	hasher.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_dir(name: &str) -> PathBuf {
		let mut p = std::env::temp_dir();
		p.push(format!("helix_ledger_test_{}_{}", name, now_ms()));
		p
	}

	#[test]
	fn ingest_and_search_roundtrip() {
		let root = temp_dir("roundtrip");
		let ledger = LocalLedger::open(&root).expect("open ledger");

		let _ = ledger
			.ingest_text("note://1", "Hello manifold world")
			.expect("ingest text");

		let hits = ledger.search("manifold", 10).expect("search");
		assert_eq!(hits.len(), 1);
		assert_eq!(hits[0].source, "note://1");
		assert!(hits[0].snippet.to_lowercase().contains("manifold"));

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn persistence_survives_reopen() {
		let root = temp_dir("persist");
		let ledger = LocalLedger::open(&root).expect("open ledger");
		let _ = ledger
			.ingest_text("note://2", "z equals x times y")
			.expect("ingest");

		let reopened = LocalLedger::open(&root).expect("reopen");
		let hits = reopened.search("times", 5).expect("search");
		assert_eq!(hits.len(), 1);
		assert_eq!(hits[0].source, "note://2");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn ingest_path_skips_filtered_dirs_and_binary_files() {
		let root = temp_dir("filters");
		let source = root.join("source");
		let target_dir = source.join("target");
		fs::create_dir_all(&target_dir).expect("make target dir");
		fs::write(source.join("keep.txt"), "manifold keep").expect("write keep");
		fs::write(target_dir.join("drop.txt"), "should not be ingested").expect("write drop");
		fs::write(source.join("image.png"), [137, 80, 78, 71, 13, 10, 26, 10]).expect("write png");

		let ledger_root = root.join("vault");
		let ledger = LocalLedger::open(&ledger_root).expect("open ledger");
		let entries = ledger.ingest_path(&source).expect("ingest path");

		assert_eq!(entries.len(), 1);
		assert!(entries[0].source.ends_with("keep.txt"));

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn save_and_retrieve_connection() {
		let root = temp_dir("conn_save");
		let ledger = LocalLedger::open(&root).expect("open ledger");

		let rec = ConnectionRecord {
			platform: "bluesky".to_string(),
			handle: "alice.example".to_string(),
			did: "did:plc:abc123".to_string(),
			access_jwt: "access-token".to_string(),
			refresh_jwt: Some("refresh-token".to_string()),
			expires_at_ms: 9_999_999_999_999,
			updated_at_ms: 1_000_000_000_000,
			status: Default::default(),
		};
		ledger.save_connection(&rec).expect("save");

		let retrieved = ledger
			.get_connection("bluesky", "alice.example")
			.expect("get")
			.expect("should be present");
		assert_eq!(retrieved, rec);

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn save_connection_overwrites_existing() {
		let root = temp_dir("conn_overwrite");
		let ledger = LocalLedger::open(&root).expect("open ledger");

		let first = ConnectionRecord {
			platform: "bluesky".to_string(),
			handle: "bob.example".to_string(),
			did: "did:plc:first".to_string(),
			access_jwt: "token-v1".to_string(),
			refresh_jwt: None,
			expires_at_ms: 1_000,
			updated_at_ms: 500,
			status: Default::default(),
		};
		ledger.save_connection(&first).expect("save first");

		let second = ConnectionRecord {
			platform: "bluesky".to_string(),
			handle: "bob.example".to_string(),
			did: "did:plc:second".to_string(),
			access_jwt: "token-v2".to_string(),
			refresh_jwt: Some("refresh-v2".to_string()),
			expires_at_ms: 9_999,
			updated_at_ms: 2_000,
			status: Default::default(),
		};
		ledger.save_connection(&second).expect("save second");

		let retrieved = ledger
			.get_connection("bluesky", "bob.example")
			.expect("get")
			.expect("should be present");
		assert_eq!(retrieved.access_jwt, "token-v2");
		assert_eq!(retrieved.did, "did:plc:second");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn get_connection_returns_none_when_absent() {
		let root = temp_dir("conn_absent");
		let ledger = LocalLedger::open(&root).expect("open ledger");
		let result = ledger
			.get_connection("bluesky", "nobody.example")
			.expect("get");
		assert!(result.is_none());
		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn legacy_entries_log_migrated_on_open() {
		let root = temp_dir("legacy_entries");
		fs::create_dir_all(&root).unwrap();
		let ts: u128 = 1_700_000_000_000;
		let cid = "aaabbbccc";
		let source = "file://legacy.txt";
		let text = "hello from the old world";
		fs::write(
			root.join("entries.log"),
			format!("{ts}\t{cid}\t{source}\t{text}\n"),
		).unwrap();
		let ledger = LocalLedger::open(&root).expect("open after legacy");
		assert!(root.join("entries.log.bak").exists(), "legacy file not renamed");
		assert!(!root.join("entries.log").exists(), "legacy file still present");
		let hits = ledger.search("old world", 5).expect("search");
		assert_eq!(hits.len(), 1);
		assert_eq!(hits[0].source, source);
		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn legacy_connections_json_migrated_on_open() {
		let root = temp_dir("legacy_conns");
		fs::create_dir_all(&root).unwrap();
		let rec = ConnectionRecord {
			platform: "bluesky".to_string(),
			handle: "legacy.example".to_string(),
			did: "did:plc:legacy".to_string(),
			access_jwt: "jwt-legacy".to_string(),
			refresh_jwt: None,
			expires_at_ms: 9_999_999,
			updated_at_ms: 1_000_000,
			status: Default::default(),
		};
		let mut map = std::collections::HashMap::new();
		map.insert("bluesky:legacy.example".to_string(), rec.clone());
		fs::write(
			root.join("connections.json"),
			serde_json::to_string(&map).unwrap(),
		).unwrap();
		let ledger = LocalLedger::open(&root).expect("open after legacy conns");
		assert!(root.join("connections.json.bak").exists(), "legacy file not renamed");
		assert!(!root.join("connections.json").exists(), "legacy file still present");
		let retrieved = ledger
			.get_connection("bluesky", "legacy.example")
			.expect("get")
			.expect("should be present");
		assert_eq!(retrieved, rec);
		let _ = fs::remove_dir_all(root);
	}
}
