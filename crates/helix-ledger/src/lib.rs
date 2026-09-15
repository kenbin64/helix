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

/// Turning a document into the shared properties it carries, so that
/// `traverse` has edges to walk.
pub mod lenses;

/// Splitting a document into the parts it is made of: the descent.
pub mod parts;

/// What a media file is made of, read from the file's own header.
pub mod media_meta;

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

/// Files not worth a node at all: build output and linkable objects. Nobody
/// searches for a `.dll`, and indexing `target/` would bury everything else.
///
/// Media and documents used to be in this list, which meant a photograph or a
/// PDF was not merely unopenable, it was ABSENT: not searchable, not reachable,
/// not something you could drill into. They are now ingested as descriptors by
/// `ingest_media`, with the bytes left on disk and served from there.
const SKIP_FILE_EXTS: &[&str] = &[
	"dll", "so", "dylib", "a", "lib", "class", "o", "obj", "pdb", "rlib",
	"rmeta", "d", "bin",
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

		// THE DIMENSIONS.
		//
		// The point above addresses this document by its source, which is unique
		// to it and therefore connects it to nothing. `traverse` walks outward
		// along SHARED lenses, so without the points below the graph has no
		// edges and every traversal stops at hop 0. Measured on this repository
		// before this change: 75 points, 75 distinct lenses, zero shared.
		//
		// Each lens is a property another document can also carry: its folder,
		// its type, an address, a host, a date, a reference, a recurring term.
		// See `lenses.rs` for why each one is bounded the way it is.
		for lens in crate::lenses::extract(&source, &text) {
			self.conn.execute(
				"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
				params![timestamp_ms as i64, &lens, &cid],
			).map_err(db_err)?;
		}

		self.hot_push(&source, &cid);
		Ok(LedgerEntry { timestamp_ms, cid, source, text })
	}

	/// Ingest a single file into the ledger as text.
	pub fn ingest_file(&self, path: impl AsRef<Path>) -> io::Result<LedgerEntry> {
		// Stored absolute, for the same reason as `ingest_path`.
		let resolved = absolute(path.as_ref())?;
		let path = resolved.as_path();
		if should_skip_file_path(path) {
			return Err(io::Error::new(
				io::ErrorKind::InvalidInput,
				format!("filtered file type: {}", path.display()),
			));
		}
		// The DECLARED type decides first. A .png is an image whether or not its
		// opening bytes happen to pass a text sniff, and a short one can: an
		// 8-byte PNG header contains no null byte and reads as text, which is
		// how a picture ended up indexed as gibberish instead of as a picture.
		let declared = path.extension().and_then(|e| e.to_str())
			.unwrap_or("").to_ascii_lowercase();
		// Some formats have a media KIND but text CONTENT. A CSV is a
		// spreadsheet and an SVG is an image, and both should still be read and
		// indexed: storing only a descriptor would make their contents
		// unsearchable, which is a worse failure than a slightly odd label.
		let readable_as_text = matches!(declared.as_str(), "csv" | "svg" | "rtf");
		if !readable_as_text && media_kind(&declared) != "binary" {
			let size = fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
			return self.ingest_media(path, size);
		}

		let bytes = fs::read(path)?;
		if looks_binary(&bytes) {
			// AN IMAGE IS NOT AN ABSENCE.
			//
			// This used to refuse the file outright, so photographs, PDFs and
			// Office documents were not in the vault at all: unsearchable,
			// unreachable, and impossible to drill into. But the bytes were
			// never the useful part of a PNG anyway. What a person searches for
			// is its name, where it lives, when it was taken, what kind of thing
			// it is, and those are all knowable without decoding it.
			//
			// So a media file is stored as a DESCRIPTOR: the facts about it,
			// indexed as text. The file itself stays on disk and is served from
			// there when the interface needs to show it.
			return self.ingest_media(path, bytes.len());
		}
		let text = String::from_utf8_lossy(&bytes).into_owned();
		self.ingest_text(path.display().to_string(), text)
	}

	/// Ingest one file or every file recursively under a directory.
	pub fn ingest_path(&self, path: impl AsRef<Path>) -> io::Result<Vec<LedgerEntry>> {
		// ABSOLUTE PATHS ONLY.
		//
		// Ingesting "." stored every source as ".\decisions\0004.md". Those
		// resolve only from the folder the ingest ran in, so a server started
		// anywhere else could not open, reveal or rename a single file, and the
		// folder library showed up named "." The root is resolved once here,
		// and everything beneath it inherits an absolute path.
		let resolved = absolute(path.as_ref())?;
		let path = resolved.as_path();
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

	/// Store a file whose bytes are not text: an image, a PDF, an Office
	/// document, an audio file.
	///
	/// The descriptor is what gets indexed, so the thing is findable by name,
	/// folder, kind and size. The bytes stay where they are; `source_for` leads
	/// back to them when something needs to display or open the real file.
	pub fn ingest_media(&self, path: &Path, size: usize) -> io::Result<LedgerEntry> {
		let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
		let ext = path.extension().and_then(|e| e.to_str())
			.unwrap_or("").to_ascii_lowercase();
		let kind = media_kind(&ext);

		// Written as prose rather than a JSON blob because this string is what
		// FTS5 indexes: a search for "screenshot png" should find it.
		let descriptor = format!(
			"{name}\n{kind} file, {ext} format\n{size} bytes\n{}",
			path.display()
		);

		let entry = self.ingest_text(path.display().to_string(), descriptor)?;

		// One more lens than a text file gets: the kind, so every image in the
		// vault is one hop from every other.
		self.conn.execute(
			"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
			params![now_ms() as i64, format!("lens:kind:{kind}"), &entry.cid],
		).map_err(db_err)?;

		// THE SEED DIRECTION FOR MEDIA.
		//
		// Facts the camera wrote into the file become lenses, so photographs
		// gather by the day they were taken or the device that took them
		// without anybody tagging anything. Only the groupable ones: an exact
		// pixel size gathers nothing, while "portrait" gathers every portrait.
		//
		// Read from the header alone, so a large photograph costs no more than
		// a small one.
		if let Ok(head) = read_head(path, 65_536) {
			for fact in media_meta::read(&head) {
				if !fact.groupable || fact.value.is_empty() { continue; }
				let lens = format!("lens:{}:{}",
					fact.label.replace(' ', "-"),
					fact.value.to_ascii_lowercase());
				self.conn.execute(
					"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
					params![now_ms() as i64, lens, &entry.cid],
				).map_err(db_err)?;
			}
		}

		Ok(entry)
	}

	/// Fields a person can write about a file. These are the names Windows and
	/// photo tools use, so what is typed here matches what is seen elsewhere.
	pub const ANNOTATION_FIELDS: &'static [(&'static str, &'static str)] = &[
		("title",       "Title"),
		("description", "Description"),
		("comment",     "Comments"),
		("tags",        "Tags"),
	];

	/// Everything written about a file by hand.
	pub fn annotations(&self, cid: &str) -> io::Result<Vec<(String, String)>> {
		let mut out = Vec::new();
		for (key, _) in Self::ANNOTATION_FIELDS {
			if let Some(value) = self.get_config(&format!("meta://node/{cid}/{key}"))? {
				if !value.trim().is_empty() {
					out.push(((*key).to_string(), value));
				}
			}
		}
		Ok(out)
	}

	/// Write a description, a title, a comment or a set of tags onto a file.
	///
	/// THE SOURCE FILE IS NOT TOUCHED. Writing EXIF or Office properties back
	/// into the bytes means re-encoding somebody's original, and a bug there
	/// costs them the file. The spec allows both routes; this is the one that
	/// cannot destroy anything, so it is the one that exists first.
	///
	/// Three things happen, because an annotation nobody can find is not worth
	/// storing:
	///
	///   - the value is kept, so it can be read back and edited
	///   - the text is indexed as its own small document beside the file, so a
	///     search for words you wrote finds the thing you wrote them about
	///   - tags become lenses, so tagging two photographs "blender" puts them
	///     one hop apart without any folder changing
	pub fn annotate(&self, cid: &str, field: &str, value: &str) -> io::Result<()> {
		if !Self::ANNOTATION_FIELDS.iter().any(|(k, _)| *k == field) {
			return Err(io::Error::new(
				io::ErrorKind::InvalidInput,
				format!("not an annotation field: {field}"),
			));
		}
		let value = value.trim();
		self.set_node_meta(cid, field, value)?;

		// Replace rather than accumulate: editing a description twice should
		// leave one, not two.
		let note_source = format!("annotation://{cid}/{field}");
		self.conn.execute("DELETE FROM points WHERE y = ?1", params![&note_source])
			.map_err(db_err)?;

		if !value.is_empty() {
			// Indexed beside the file, and joined to it by a lens so the two
			// are one hop apart in either direction.
			let note = self.ingest_text(note_source, value.to_string())?;
			let link = format!("lens:annotates:{cid}");
			for target in [&note.cid, &cid.to_string()] {
				self.conn.execute(
					"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
					params![now_ms() as i64, &link, target],
				).map_err(db_err)?;
			}
		}

		if field == "tags" {
			// Tags are the one annotation whose whole purpose is grouping, so
			// each becomes its own lens. Rewritten wholesale, because removing
			// a tag has to actually remove it.
			self.conn.execute(
				"DELETE FROM points WHERE x = ?1 AND y LIKE 'lens:tag:%'",
				params![cid],
			).map_err(db_err)?;
			for tag in value.split(',') {
				let tag = tag.trim().to_ascii_lowercase();
				if tag.is_empty() { continue; }
				self.conn.execute(
					"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
					params![now_ms() as i64, format!("lens:tag:{tag}"), cid],
				).map_err(db_err)?;
			}
		}

		Ok(())
	}

	/// Rename the file behind a document, and move the index with it.
	///
	/// THE FIRST OPERATION THAT CHANGES A DISK. Everything before this only
	/// read. So the checks come before the act, and the act happens in an order
	/// that cannot leave the two out of step:
	///
	///   1. refuse a name that is not a name (empty, a path, a reserved
	///      character, a Windows device name)
	///   2. refuse if something already exists there, rather than overwriting
	///   3. rename on disk FIRST, because that is the step that can fail
	///   4. only then move the index, which cannot fail in a way that loses data
	///
	/// NOT REVERSIBLE YET. The operation journal the spec calls for does not
	/// exist, so there is no undo. Refusing to overwrite is the only safety
	/// here, and the caller should say so rather than implying more.
	pub fn rename_source(&self, cid: &str, new_name: &str) -> io::Result<String> {
		let invalid = |m: &str| io::Error::new(io::ErrorKind::InvalidInput, m.to_string());

		let name = new_name.trim();
		if name.is_empty() {
			return Err(invalid("a name cannot be empty"));
		}
		if name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
			return Err(invalid("a name cannot contain / \\ : * ? \" < > |"));
		}
		if name == "." || name == ".." || name.ends_with('.') || name.ends_with(' ') {
			return Err(invalid("that name is not usable on this filesystem"));
		}
		// Windows refuses these whatever the extension.
		let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
		const RESERVED: &[&str] = &[
			"CON", "PRN", "AUX", "NUL",
			"COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
			"LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
		];
		if RESERVED.contains(&stem.as_str()) {
			return Err(invalid("that name is reserved by the operating system"));
		}

		let old_source = self.source_for(cid)?
			.ok_or_else(|| invalid("no source recorded for that id"))?;
		let old_path = PathBuf::from(&old_source);
		if !old_path.exists() {
			return Err(invalid("the file is no longer on disk"));
		}
		let parent = old_path.parent()
			.ok_or_else(|| invalid("that file has no folder"))?;
		let new_path = parent.join(name);

		if new_path == old_path {
			return Ok(old_source);      // nothing to do, and not an error
		}
		if new_path.exists() {
			return Err(io::Error::new(
				io::ErrorKind::AlreadyExists,
				format!("{name} already exists in that folder"),
			));
		}

		// Disk first: if this fails, the index is still correct.
		fs::rename(&old_path, &new_path)?;
		let new_source = new_path.display().to_string();

		// Then the index. The source point moves, and the structural lenses are
		// rebuilt because a new name can mean a new extension.
		self.conn.execute(
			"UPDATE points SET y = ?1 WHERE x = ?2 AND y = ?3",
			params![&new_source, cid, &old_source],
		).map_err(db_err)?;
		self.conn.execute(
			"DELETE FROM points WHERE x = ?1 AND (y LIKE 'lens:dir:%' OR y LIKE 'lens:ext:%')",
			params![cid],
		).map_err(db_err)?;
		for lens in lenses::extract(&new_source, "") {
			self.conn.execute(
				"INSERT OR IGNORE INTO points (timestamp_ms, y, x) VALUES (?1, ?2, ?3)",
				params![now_ms() as i64, &lens, cid],
			).map_err(db_err)?;
		}

		Ok(new_source)
	}

	/// The source a document was ingested under: its path, or the URI it came
	/// from. Lens points are skipped, because those are edges rather than the
	/// thing itself.
	pub fn source_for(&self, cid: &str) -> io::Result<Option<String>> {
		let mut stmt = self.conn.prepare(
			"SELECT y FROM points \
			 WHERE x = ?1 AND y NOT LIKE 'lens:%' \
			 ORDER BY timestamp_ms LIMIT 1",
		).map_err(db_err)?;
		let mut rows = stmt.query(params![cid]).map_err(db_err)?;
		match rows.next().map_err(db_err)? {
			Some(row) => Ok(Some(row.get(0).map_err(db_err)?)),
			None => Ok(None),
		}
	}

	/// Climbing UP: everything this document is a part of.
	///
	/// Returns each lens it carries together with how many documents share
	/// that lens. A lens shared with nothing is still returned, with a count of
	/// one, because "this is the only thing here from that day" is an answer
	/// rather than an absence.
	pub fn lenses_for(&self, cid: &str) -> io::Result<Vec<(String, usize)>> {
		let mut stmt = self.conn.prepare(
			"SELECT p.y, (SELECT COUNT(DISTINCT q.x) FROM points q WHERE q.y = p.y) \
			 FROM points p \
			 WHERE p.x = ?1 AND p.y LIKE 'lens:%' \
			 GROUP BY p.y \
			 ORDER BY 2 DESC, p.y",
		).map_err(db_err)?;
		let rows = stmt.query_map(params![cid], |row| {
			Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
		}).map_err(db_err)?;
		let mut out = Vec::new();
		for row in rows { out.push(row.map_err(db_err)?); }
		Ok(out)
	}

	/// The groups a vault organises itself into: every lens of one kind, with
	/// how many documents it gathers, largest first.
	///
	/// This is what lets a navigation pane offer "Pictures", "Landscape" or
	/// "Taken 2026-05-21" without anybody creating a folder or moving a file.
	/// A lens gathering a single document is left out, because a group of one
	/// organises nothing.
	pub fn lens_counts(&self, kind: &str, limit: usize) -> io::Result<Vec<(String, usize)>> {
		let prefix = format!("lens:{kind}:");
		let mut stmt = self.conn.prepare(
			"SELECT substr(y, ?1), COUNT(DISTINCT x) AS n \
			 FROM points WHERE y LIKE ?2 \
			 GROUP BY y HAVING n > 1 \
			 ORDER BY n DESC, y LIMIT ?3",
		).map_err(db_err)?;
		let rows = stmt.query_map(
			params![(prefix.len() + 1) as i64, format!("{prefix}%"), limit as i64],
			|row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize)),
		).map_err(db_err)?;
		let mut out = Vec::new();
		for row in rows { out.push(row.map_err(db_err)?); }
		Ok(out)
	}

	/// Every document carrying a given lens. The other half of climbing up:
	/// having found what this thing belongs to, see what else belongs to it.
	pub fn documents_with_lens(&self, lens: &str, limit: usize)
		-> io::Result<Vec<(String, String)>>
	{
		let mut stmt = self.conn.prepare(
			"SELECT DISTINCT p.x, \
			   (SELECT q.y FROM points q \
			     WHERE q.x = p.x AND q.y NOT LIKE 'lens:%' LIMIT 1) \
			 FROM points p WHERE p.y = ?1 LIMIT ?2",
		).map_err(db_err)?;
		let rows = stmt.query_map(params![lens, limit as i64], |row| {
			Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?.unwrap_or_default()))
		}).map_err(db_err)?;
		let mut out = Vec::new();
		for row in rows { out.push(row.map_err(db_err)?); }
		Ok(out)
	}

	/// The stored text of one document, for drilling down into its parts.
	pub fn content_for(&self, cid: &str) -> io::Result<Option<String>> {
		let mut stmt = self.conn
			.prepare("SELECT z FROM content WHERE x = ?1")
			.map_err(db_err)?;
		let mut rows = stmt.query(params![cid]).map_err(db_err)?;
		match rows.next().map_err(db_err)? {
			Some(row) => Ok(Some(row.get(0).map_err(db_err)?)),
			None => Ok(None),
		}
	}

	/// Return all currently stored entries, ordered by insertion sequence.
	///
	/// Joins `points` (pointer surface) with `content` (deduplicated z store)
	/// to reconstruct each [`LedgerEntry`].
	pub fn all_entries(&self) -> io::Result<Vec<LedgerEntry>> {
		let mut stmt = self.conn.prepare(
			// Lens points are edges, not documents. Without this filter a file
			// carrying twelve lenses would be returned twelve times.
			"SELECT p.timestamp_ms, c.x, p.y, c.z \
			 FROM points p JOIN content c ON c.x = p.x \
			 WHERE p.y NOT LIKE 'lens:%' \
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
			// A document is returned once, under its source. Lens points carry
			// the edges traverse walks; joining them here would repeat every hit
			// once per lens it happens to hold.
			"SELECT c.x, p.y, c.z \
			 FROM content_fts \
			 JOIN content c ON c.rowid = content_fts.rowid \
			 JOIN points  p ON p.x     = c.x \
			 WHERE content_fts MATCH ?1 AND p.y NOT LIKE 'lens:%' \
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
			   AND p.y NOT LIKE 'lens:%' \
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

		// SEEDS GET A SHARE, NOT THE WHOLE BUDGET.
		//
		// `limit` used to cap the seed query AND the final result, so a common
		// word filled every slot with hop-0 documents and the traversal looked
		// broken when it was only crowded out. Measured on a real vault:
		// "bingham" at limit 10 returned 10 documents and no hops at all, while
		// the same query at limit 40 returned 28 documents and 12 reached by
		// shared lenses. The hops were always there; there was no room to show
		// them.
		//
		// A third of the budget, and never fewer than three, so a narrow query
		// still seeds properly while a broad one leaves space to travel.
		let seed_limit = (limit / 3).max(3);

		// Step 1: FTS5 seed — activated content nodes at hop 0
		let mut stmt = self.conn.prepare(
			"SELECT c.x, c.z \
			 FROM content_fts \
			 JOIN content c ON c.rowid = content_fts.rowid \
			 WHERE content_fts MATCH ?1 \
			 LIMIT ?2",
		).map_err(db_err)?;
		let seeds: Vec<(String, String)> = stmt
			.query_map(params![fts_query, seed_limit as i64], |row| {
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
		// For each result beyond the seeds, the lens that carried the
		// traversal to it.
		let mut reached_via: HashMap<String, String> = HashMap::new();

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
				// `via` carries the lens each step actually travelled along.
				// It used to be reconstructed afterwards as "the most recent
				// point written to this document", which named an arbitrary
				// property: measured on a real vault, 42 of 65 related results
				// came back with no usable reason at all. SQLite returns the
				// bare `via` from the row holding MIN(hop), so each result
				// reports the lens of its shortest route.
				let sql = format!(
					"WITH RECURSIVE activated(x, hop, via) AS ( \
					    SELECT x, 0, NULL FROM content WHERE x IN ({placeholders}) \
					    UNION \
					    SELECT p2.x, a.hop + 1, p1.y \
					    FROM activated a \
					    JOIN points p1 ON p1.x = a.x AND p1.y LIKE 'lens:%' \
					    JOIN points p2 ON p2.y = p1.y AND p2.x != a.x \
					    WHERE a.hop < ?{depth_param} \
					) \
					SELECT c.x, c.z, MIN(a.hop) AS distance, a.via \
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
				let cte_rows: Vec<(String, String, usize, Option<String>)> = stmt
					.query_map(param_refs.as_slice(), |row| {
						Ok((
							row.get::<_, String>(0)?,
							row.get::<_, String>(1)?,
							row.get::<_, i64>(2)? as usize,
							row.get::<_, Option<String>>(3)?,
						))
					})
					.map_err(db_err)?
					.collect::<Result<_, _>>()
					.map_err(db_err)?;
				for (x, _, _, via) in &cte_rows {
					if let Some(via) = via {
						reached_via.insert(x.clone(), via.clone());
					}
				}
				activated = cte_rows.into_iter().map(|(x, z, hop, _)| (x, z, hop)).collect();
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
			// Invoking y: the lens this result was reached along, when the
			// traversal recorded one; otherwise the most recent pointer to x.
			let y_invoked = if let Some(via) = reached_via.get(x) {
				via.clone()
			} else {
				self.conn
				.query_row(
					"SELECT y FROM points WHERE x = ?1 ORDER BY timestamp_ms DESC LIMIT 1",
					params![x],
					|row| row.get::<_, String>(0),
				)
				.unwrap_or_else(|_| x.clone())
			};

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

/// An absolute path, without Windows' `\\?\` verbatim prefix.
///
/// `fs::canonicalize` returns `\\?\C:\Users\...` on Windows. That prefix is
/// correct but leaks into every displayed path and every lens, and Explorer does
/// not accept it on the command line, so it is removed here.
fn absolute(path: &Path) -> io::Result<PathBuf> {
	let canonical = fs::canonicalize(path)?;
	let text = canonical.to_string_lossy();
	if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
		return Ok(PathBuf::from(format!(r"\\{rest}")));
	}
	if let Some(rest) = text.strip_prefix(r"\\?\") {
		return Ok(PathBuf::from(rest));
	}
	Ok(canonical)
}

/// Read at most `limit` bytes from the start of a file. Headers are all the
/// metadata readers need, and a forty-megabyte photograph should not be loaded
/// to learn that it is landscape.
fn read_head(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
	use std::io::Read;
	let mut file = fs::File::open(path)?;
	let mut buffer = vec![0u8; limit];
	let read = file.read(&mut buffer)?;
	buffer.truncate(read);
	Ok(buffer)
}

/// What sort of thing a file extension names, in the words a person would use.
///
/// Used both as a lens (every image is one hop from every other image) and as
/// the label the interface shows, so "png" is presented as an image rather than
/// as three letters.
pub fn media_kind(ext: &str) -> &'static str {
	match ext {
		"png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tiff" | "tif"
		| "heic" | "svg" | "ico" | "avif" => "image",
		"pdf" => "pdf",
		"doc" | "docx" | "odt" | "rtf" | "pages" => "document",
		"xls" | "xlsx" | "ods" | "csv" | "numbers" => "spreadsheet",
		"ppt" | "pptx" | "odp" | "key" => "presentation",
		"mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" => "audio",
		"mp4" | "mov" | "avi" | "mkv" | "webm" | "wmv" | "m4v" => "video",
		"zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" => "archive",
		"ttf" | "otf" | "woff" | "woff2" => "font",
		"exe" | "dll" | "so" | "dylib" | "msi" => "program",
		_ => "binary",
	}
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
	fn an_annotation_is_readable_searchable_and_leaves_the_file_alone() {
		let root = temp_dir("annotate");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		let file = source.join("photo.png");
		fs::write(&file, [137, 80, 78, 71, 13, 10, 26, 10]).expect("write");
		let before = fs::read(&file).expect("read");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let entry = ledger.ingest_file(&file).expect("ingest");

		ledger.annotate(&entry.cid, "description",
			"The saddle surface rendered in Blender").expect("annotate");

		// Readable back, for editing.
		let notes = ledger.annotations(&entry.cid).expect("annotations");
		assert_eq!(notes.len(), 1);
		assert_eq!(notes[0].0, "description");
		assert!(notes[0].1.contains("saddle"));

		// Findable by words that appear nowhere in the file or its name.
		let hits = ledger.search("Blender", 5).expect("search");
		assert!(!hits.is_empty(), "an annotation nobody can find is not worth storing");

		// And the original bytes are untouched.
		assert_eq!(fs::read(&file).expect("read after"), before,
			"annotating must never rewrite somebody's file");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn tags_become_lenses_so_tagged_things_gather() {
		let root = temp_dir("tags");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		fs::write(source.join("a.png"), [137, 80, 78, 71, 13, 10, 26, 10]).expect("a");
		fs::write(source.join("b.png"), [137, 80, 78, 71, 13, 10, 26, 11]).expect("b");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let a = ledger.ingest_file(source.join("a.png")).expect("ingest a");
		let b = ledger.ingest_file(source.join("b.png")).expect("ingest b");

		ledger.annotate(&a.cid, "tags", "blender, saddle").expect("tag a");
		ledger.annotate(&b.cid, "tags", "Blender, helix").expect("tag b");

		// Case and spacing must not split a tag into two groups.
		let shared = ledger.documents_with_lens("lens:tag:blender", 10).expect("by tag");
		assert_eq!(shared.len(), 2, "both files carry the tag, however it was typed");

		// Removing a tag removes the grouping, rather than leaving it behind.
		ledger.annotate(&a.cid, "tags", "saddle").expect("retag a");
		let after = ledger.documents_with_lens("lens:tag:blender", 10).expect("by tag");
		assert_eq!(after.len(), 1, "a removed tag must stop grouping");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn editing_an_annotation_replaces_it_rather_than_accumulating() {
		let root = temp_dir("annotate_edit");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		fs::write(source.join("n.txt"), "body").expect("write");
		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let entry = ledger.ingest_file(source.join("n.txt")).expect("ingest");

		ledger.annotate(&entry.cid, "title", "first attempt").expect("first");
		ledger.annotate(&entry.cid, "title", "second attempt").expect("second");

		let notes = ledger.annotations(&entry.cid).expect("annotations");
		assert_eq!(notes.len(), 1);
		assert_eq!(notes[0].1, "second attempt");
		assert!(ledger.search("first attempt", 5).expect("search").is_empty(),
			"the replaced text must not linger in the index");

		// Clearing it removes it entirely.
		ledger.annotate(&entry.cid, "title", "").expect("clear");
		assert!(ledger.annotations(&entry.cid).expect("after clear").is_empty());

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn every_related_result_names_the_property_that_connected_it() {
		// One note mentions a word; another shares only its folder. The second
		// is related, and must say WHY: an arbitrary pointer is not a reason.
		let root = temp_dir("via");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		fs::write(source.join("seed.txt"), "palladium lattice notes").expect("seed");
		fs::write(source.join("neighbour.txt"), "unrelated wording entirely").expect("neighbour");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		ledger.ingest_path(&source).expect("ingest");

		let nodes = ledger.traverse("palladium", 2, TraversalMode::Congregate, 20)
			.expect("traverse");
		let related: Vec<_> = nodes.iter().filter(|n| n.hop > 0).collect();
		assert!(!related.is_empty(), "the neighbour is reached through its folder");

		for n in related {
			assert!(n.y_invoked.starts_with("lens:"),
				"hop {} result gave {:?} instead of the lens it travelled along",
				n.hop, n.y_invoked);
			let own = ledger.lenses_for(&n.x).expect("lenses");
			assert!(own.iter().any(|(y, _)| *y == n.y_invoked),
				"the reason must be a property this result actually carries");
		}

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn a_relative_ingest_stores_absolute_paths() {
		// A source stored as ".\notes.txt" can only be opened from the folder
		// the ingest ran in. It must be usable from anywhere.
		let root = temp_dir("absolute");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		fs::write(source.join("notes.txt"), "absolute path check").expect("write");

		fs::create_dir_all(source.join("sub")).expect("make sub");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		// A path that names the right folder without being in normal form. The
		// working directory is not changed, because tests share it and run in
		// parallel.
		let roundabout = source.join("sub").join("..").join(".");
		let entries = ledger.ingest_path(&roundabout).expect("ingest");

		assert_eq!(entries.len(), 1);
		let stored = &entries[0].source;
		assert!(Path::new(stored).is_absolute(), "stored {stored:?}");
		assert!(!stored.starts_with(r"\?\"), "no verbatim prefix leaks out: {stored:?}");
		assert!(Path::new(stored).exists(), "the stored path opens from anywhere");

		let lenses = ledger.lenses_for(&entries[0].cid).expect("lenses");
		assert!(!lenses.iter().any(|(y, _)| y.ends_with("/.") || y.contains("/../") || y == "lens:dir:."),
			"no folder library named with . or ..: {lenses:?}");
		assert!(!stored.contains(r"\..\") && !stored.contains(r"\.\"),
			"the stored path is in normal form: {stored:?}");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn a_vault_offers_its_own_groups_without_folders() {
		let root = temp_dir("groups");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		for name in ["a.png", "b.png", "c.png"] {
			fs::write(source.join(name), [137, 80, 78, 71, 13, 10, 26, 10]).expect("png");
		}
		fs::write(source.join("notes.txt"), "plain text").expect("txt");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		ledger.ingest_path(&source).expect("ingest");

		let kinds = ledger.lens_counts("kind", 10).expect("kinds");
		assert_eq!(kinds, vec![("image".to_string(), 3)],
			"three pictures make a Pictures group; the text file is not a kind group of one");

		let exts = ledger.lens_counts("ext", 10).expect("exts");
		assert!(exts.iter().any(|(n, c)| n == "png" && *c == 3));
		assert!(!exts.iter().any(|(n, _)| n == "txt"),
			"a group of one organises nothing, so it is left out");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn an_unknown_annotation_field_is_refused() {
		let root = temp_dir("annotate_bad");
		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let entry = ledger.ingest_text("note://x", "body").expect("ingest");
		assert!(ledger.annotate(&entry.cid, "arbitrary", "value").is_err());
		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn rename_moves_the_file_and_the_index_together() {
		let root = temp_dir("rename");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		let original = source.join("before.txt");
		fs::write(&original, "manifold content").expect("write");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let entry = ledger.ingest_file(&original).expect("ingest");

		let renamed = ledger.rename_source(&entry.cid, "after.md").expect("rename");
		assert!(renamed.ends_with("after.md"));
		assert!(!original.exists(), "the old file is gone from disk");
		assert!(source.join("after.md").exists(), "the new one is there");

		// The index moved with it: searching still finds it, under the new name.
		let hits = ledger.search("manifold", 5).expect("search");
		assert_eq!(hits.len(), 1);
		assert!(hits[0].source.ends_with("after.md"),
			"a stale source would make every later action address the wrong file");

		// And the type lens was rebuilt, because the extension changed.
		let lenses = ledger.lenses_for(&entry.cid).expect("lenses");
		assert!(lenses.iter().any(|(y, _)| y == "lens:ext:md"), "got {lenses:?}");
		assert!(!lenses.iter().any(|(y, _)| y == "lens:ext:txt"),
			"the old extension must not linger");

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn rename_refuses_what_it_cannot_do_safely() {
		let root = temp_dir("rename_guard");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		fs::write(source.join("a.txt"), "first").expect("write a");
		fs::write(source.join("taken.txt"), "second").expect("write b");

		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let entry = ledger.ingest_file(source.join("a.txt")).expect("ingest");

		// Never silently overwrite somebody else's file.
		assert!(ledger.rename_source(&entry.cid, "taken.txt").is_err(),
			"renaming onto an existing file would destroy it");
		assert!(source.join("taken.txt").exists());
		assert_eq!(fs::read_to_string(source.join("taken.txt")).unwrap(), "second",
			"the other file is untouched");

		// A name must be a name, not a path.
		for bad in ["", "   ", "../escape.txt", "sub/dir.txt", "q?.txt", "CON", "nul.txt"] {
			assert!(ledger.rename_source(&entry.cid, bad).is_err(),
				"{bad:?} should be refused");
		}

		// After every refusal the original is still where it was.
		assert!(source.join("a.txt").exists());
		let hits = ledger.search("first", 5).expect("search");
		assert!(hits[0].source.ends_with("a.txt"));

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn renaming_to_the_same_name_is_not_an_error() {
		let root = temp_dir("rename_same");
		let source = root.join("source");
		fs::create_dir_all(&source).expect("make dir");
		fs::write(source.join("same.txt"), "content").expect("write");
		let ledger = LocalLedger::open(root.join("vault")).expect("open");
		let entry = ledger.ingest_file(source.join("same.txt")).expect("ingest");

		let result = ledger.rename_source(&entry.cid, "same.txt").expect("no-op rename");
		assert!(result.ends_with("same.txt"));
		assert!(source.join("same.txt").exists());

		let _ = fs::remove_dir_all(root);
	}

	#[test]
	fn ingest_path_skips_build_output_but_keeps_media() {
		// This test used to assert that a PNG was NOT ingested. That contract
		// changed deliberately: refusing media meant a photograph was absent
		// from the vault entirely, so it could not be found, opened or drilled
		// into. Build output is still skipped, because nobody searches for an
		// object file.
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

		assert_eq!(entries.len(), 2, "the text file and the image, not the target dir");
		assert!(entries.iter().any(|e| e.source.ends_with("keep.txt")));

		let image = entries.iter().find(|e| e.source.ends_with("image.png"))
			.expect("the png must be in the vault");
		assert!(image.text.contains("image"), "its descriptor says what kind it is");
		assert!(image.text.contains("png"), "and what format");

		// Findable by name and by kind, which is the point of storing a
		// descriptor rather than the bytes.
		assert_eq!(ledger.search("image", 10).expect("search by kind").len(), 1);

		// And it carries the kind lens, so every image sits one hop from every
		// other image.
		let lenses = ledger.lenses_for(&image.cid).expect("lenses");
		assert!(lenses.iter().any(|(y, _)| y == "lens:kind:image"),
			"got {lenses:?}");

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
