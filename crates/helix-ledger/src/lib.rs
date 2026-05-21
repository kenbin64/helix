//! # helix-ledger
//!
//! Local-first append-only ledger for testable v0.1 local search flows.
//! This implementation uses a line-oriented on-disk store so HELIX can be
//! exercised end-to-end on a single machine before the SQLite/SQLCipher/FTS5
//! backend is wired in.

#![doc(html_root_url = "https://docs.rs/helix-ledger/0.1.0")]

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
	"exe", "dll", "so", "dylib", "a", "lib", "class", "jar", "zip", "7z", "rar", "gz", "bz2", "xz",
	"png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "mp3", "wav", "flac", "m4a", "mp4", "mov",
	"avi", "mkv", "pdf", "woff", "woff2", "ttf", "otf",
];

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
	/// Number of match occurrences.
	pub matches: usize,
}

/// Local test ledger backed by an append-only text file.
#[derive(Debug, Clone)]
pub struct LocalLedger {
	root: PathBuf,
	entries_file: PathBuf,
}

impl LocalLedger {
	/// Open or create a local ledger rooted at `root`.
	pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
		let root = root.into();
		fs::create_dir_all(&root)?;
		let entries_file = root.join("entries.log");
		if !entries_file.exists() {
			File::create(&entries_file)?;
		}
		Ok(Self { root, entries_file })
	}

	/// Return root directory used by this ledger.
	#[must_use]
	pub fn root(&self) -> &Path {
		&self.root
	}

	/// Ingest raw text from a source label and append it to the ledger.
	pub fn ingest_text(&self, source: impl Into<String>, text: impl Into<String>) -> io::Result<LedgerEntry> {
		let source = source.into();
		let text = text.into();
		let timestamp_ms = now_ms();
		let cid = blake3::hash(text.as_bytes()).to_hex().to_string();
		let entry = LedgerEntry {
			timestamp_ms,
			cid,
			source,
			text,
		};
		self.append_entry(&entry)?;
		Ok(entry)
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

	/// Return all currently stored entries.
	pub fn all_entries(&self) -> io::Result<Vec<LedgerEntry>> {
		let file = File::open(&self.entries_file)?;
		let reader = BufReader::new(file);
		let mut out = Vec::new();
		for line in reader.lines() {
			let line = line?;
			if line.trim().is_empty() {
				continue;
			}
			if let Some(entry) = parse_line(&line) {
				out.push(entry);
			}
		}
		Ok(out)
	}

	/// Search ingested text with case-insensitive substring matching.
	pub fn search(&self, query: &str, limit: usize) -> io::Result<Vec<SearchHit>> {
		let query_lc = query.to_lowercase();
		let mut hits = Vec::new();
		if query_lc.is_empty() {
			return Ok(hits);
		}

		for entry in self.all_entries()? {
			let text_lc = entry.text.to_lowercase();
			let source_lc = entry.source.to_lowercase();
		let text_matches = text_lc.match_indices(&query_lc).count();
			let source_matches = source_lc.match_indices(&query_lc).count();
			let matches = text_matches + source_matches;
			if matches == 0 {
				continue;
			}
			let snippet = if text_matches > 0 {
				make_snippet(&entry.text, &query_lc)
			} else {
				format!("source={} (matched source path/uri)", entry.source)
			};
			hits.push(SearchHit {
				cid: entry.cid,
				source: entry.source,
				snippet,
				matches,
			});
		}

		hits.sort_by(|a, b| b.matches.cmp(&a.matches));
		if hits.len() > limit {
			hits.truncate(limit);
		}
		Ok(hits)
	}

	fn append_entry(&self, entry: &LedgerEntry) -> io::Result<()> {
		let mut file = OpenOptions::new().append(true).open(&self.entries_file)?;
		writeln!(
			file,
			"{}\t{}\t{}\t{}",
			entry.timestamp_ms,
			escape(&entry.cid),
			escape(&entry.source),
			escape(&entry.text)
		)
	}
}

fn now_ms() -> u128 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("system time before unix epoch")
		.as_millis()
}

fn escape(input: &str) -> String {
	input
		.replace('\\', "\\\\")
		.replace('\t', "\\t")
		.replace('\n', "\\n")
		.replace('\r', "\\r")
}

fn unescape(input: &str) -> String {
	let mut out = String::new();
	let mut chars = input.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next() {
			Some('t') => out.push('\t'),
			Some('n') => out.push('\n'),
			Some('r') => out.push('\r'),
			Some('\\') => out.push('\\'),
			Some(other) => {
				out.push('\\');
				out.push(other);
			}
			None => out.push('\\'),
		}
	}
	out
}

fn parse_line(line: &str) -> Option<LedgerEntry> {
	let mut parts = line.splitn(4, '\t');
	let ts = parts.next()?.parse::<u128>().ok()?;
	let cid = unescape(parts.next()?);
	let source = unescape(parts.next()?);
	let text = unescape(parts.next()?);
	Some(LedgerEntry {
		timestamp_ms: ts,
		cid,
		source,
		text,
	})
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
}
