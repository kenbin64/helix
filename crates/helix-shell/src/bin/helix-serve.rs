//! A small HTTP server for driving HELIX from a browser.
//!
//! Exists so the dimensional behaviour can be seen rather than described. The
//! CLI already does all of this, but a hop count in a terminal does not show
//! you what it means; clicking a result and watching unrelated documents arrive
//! does.
//!
//! Serves on 127.0.0.1 only and nothing leaves the machine. Loopback alone does
//! not protect a local server, because a hostile web page runs in the same
//! browser, so every request passes `gate`: a Host check against DNS rebinding,
//! an Origin check, and POST plus a per-run token for anything that writes.
//!
//!   cargo run -p helix-shell --bin helix-serve -- --vault .helix --port 8791
//!
//! Endpoints:
//!   GET /                          the page
//!   GET /api/stats                 vault summary and the most connective lenses
//!   GET /api/search?q=&limit=      plain FTS: documents containing the words
//!   GET /api/traverse?q=&limit=    seeds from FTS, then walks shared lenses
//!   GET /api/lenses?cid=           every lens one document carries

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use helix_core::TraversalMode;
use helix_ledger::LocalLedger;

fn main() {
	let mut args = std::env::args().skip(1);
	let mut vault = PathBuf::from(".helix");
	let mut port: u16 = 8791;

	while let Some(arg) = args.next() {
		match arg.as_str() {
			"--vault" => if let Some(v) = args.next() { vault = PathBuf::from(v); },
			"--port"  => if let Some(p) = args.next() { port = p.parse().unwrap_or(8791); },
			_ => {}
		}
	}

	let listener = match TcpListener::bind(("127.0.0.1", port)) {
		Ok(l) => l,
		Err(e) => { eprintln!("could not bind 127.0.0.1:{port}: {e}"); std::process::exit(1); }
	};

	println!("HELIX serving  http://127.0.0.1:{port}");
	println!("vault          {}", vault.display());
	println!("Ctrl+C to stop.");

	// A fresh secret per run. The page is served with it; every request that
	// changes anything must send it back. A page from any other site cannot
	// read it, so it cannot forge a rename or a note.
	let token = std::sync::Arc::new(session_token());
	let vault = std::sync::Arc::new(vault);
	let active = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));

	// ONE THREAD PER CONNECTION.
	//
	// This served connections one at a time, and a browser opens spare sockets
	// that send nothing until it needs them. Each idle one held the only worker
	// for its full read timeout, so a page with a grid of thumbnails stalled for
	// tens of seconds. Every connection now gets its own thread, and each
	// request opens its own ledger handle, which SQLite is built for.
	for stream in listener.incoming() {
		let Ok(stream) = stream else { continue };
		// A ceiling, so a flood of connections cannot exhaust the machine.
		if active.load(std::sync::atomic::Ordering::Relaxed) >= MAX_CONNECTIONS {
			drop(stream);
			continue;
		}
		let (vault, token, active) = (vault.clone(), token.clone(), active.clone());
		active.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
		std::thread::spawn(move || {
			let _ = handle(stream, &vault, port, &token);
			active.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
		});
	}
}

/// Concurrent connections served at once.
const MAX_CONNECTIONS: usize = 64;

/// 128 random bits from the standard library's per-process hash seed, so no
/// extra crate is needed for one value that only has to be unguessable.
fn session_token() -> String {
	use std::collections::hash_map::RandomState;
	use std::hash::{BuildHasher, Hasher};
	let mut out = String::new();
	for salt in [0x9e37_79b9_u64, 0x7f4a_7c15_u64] {
		let mut h = RandomState::new().build_hasher();
		h.write_u64(salt);
		h.write_u128(std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
		out.push_str(&format!("{:016x}", h.finish()));
	}
	out
}

/// Endpoints that write to the disk or to the vault.
fn is_mutation(path: &str) -> bool {
	let route = path.split('?').next().unwrap_or("");
	// Launching a program or Explorer counts too: a hostile page should not be
	// able to pop windows on somebody's desktop any more than rename a file.
	matches!(route,
		"/api/rename" | "/api/annotate" | "/api/open" | "/api/openwith" | "/api/reveal")
}

/// Most header lines read from one request, so a client cannot hold a
/// connection open by sending headers forever.
const MAX_HEADER_LINES: usize = 64;

fn handle(mut stream: TcpStream, vault: &PathBuf, port: u16, token: &str)
	-> std::io::Result<()>
{
	stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
	let mut reader = BufReader::new(stream.try_clone()?);
	let mut line = String::new();
	reader.read_line(&mut line)?;

	let mut parts = line.split_whitespace();
	let method = parts.next().unwrap_or("").to_string();
	let path = parts.next().unwrap_or("/").to_string();

	let mut host = String::new();
	let mut origin = String::new();
	let mut sent_token = String::new();
	let mut header = String::new();
	for _ in 0..MAX_HEADER_LINES {
		header.clear();
		if reader.read_line(&mut header)? <= 2 { break; }
		if let Some((name, value)) = header.split_once(':') {
			let value = value.trim().to_string();
			match name.trim().to_ascii_lowercase().as_str() {
				"host" => host = value,
				"origin" => origin = value,
				"x-helix-token" => sent_token = value,
				_ => {}
			}
		}
	}

	let (status, content_type, body) =
		match gate(&method, &path, &host, &origin, &sent_token, port, token) {
			Err(refusal) => refusal,
			Ok(()) => route(&path, vault, token),
		};
	let response = format!(
		"HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n\
		 Content-Length: {}\r\nCache-Control: no-store\r\n\
		 Connection: close\r\nX-Content-Type-Options: nosniff\r\n\
		 Referrer-Policy: no-referrer\r\n\r\n",
		body.len()
	);
	stream.write_all(response.as_bytes())?;
	stream.write_all(&body)?;
	stream.flush()
}

type Reply = (&'static str, &'static str, Vec<u8>);

/// Decide whether a request may proceed at all, before any route runs.
///
/// Two attacks this closes, both of which a 127.0.0.1 binding does NOT stop,
/// because in both the victim's own browser makes the request:
///
///   Cross-site request: any page on the internet can point an <img> or a form
///   at http://127.0.0.1:8791/api/rename. Mutations therefore require POST and
///   a token that only the real page was given.
///
///   DNS rebinding: a hostile domain can resolve to 127.0.0.1 and then read
///   responses as if it were same-origin. The Host header gives it away, so any
///   Host other than this machine's loopback name is refused outright.
fn gate(method: &str, path: &str, host: &str, origin: &str,
	sent_token: &str, port: u16, token: &str) -> Result<(), Reply>
{
	let allowed_hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
	if !allowed_hosts.iter().any(|h| h.eq_ignore_ascii_case(host)) {
		return Err(("403 Forbidden", "application/json",
			b"{\"error\":\"unexpected host\"}".to_vec()));
	}

	if !origin.is_empty() && origin != "null" {
		let ok = allowed_hosts.iter().any(|h| {
			origin.eq_ignore_ascii_case(&format!("http://{h}"))
		});
		if !ok {
			return Err(("403 Forbidden", "application/json",
				b"{\"error\":\"cross-origin request refused\"}".to_vec()));
		}
	}

	if is_mutation(path) {
		if method != "POST" {
			return Err(("405 Method Not Allowed", "application/json",
				b"{\"error\":\"changes must be sent as POST\"}".to_vec()));
		}
		if !constant_time_eq(sent_token.as_bytes(), token.as_bytes()) {
			return Err(("403 Forbidden", "application/json",
				b"{\"error\":\"missing or wrong session token\"}".to_vec()));
		}
	} else if method != "GET" {
		return Err(("405 Method Not Allowed", "application/json",
			b"{\"error\":\"method not allowed\"}".to_vec()));
	}

	Ok(())
}

/// Compare without leaking how many leading bytes matched.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
	if a.len() != b.len() { return false; }
	a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn route(path: &str, vault: &PathBuf, token: &str) -> Reply {
	if path == "/" || path.starts_with("/?") {
		// The three scripts are joined into the page, then the token is set.
		// Order matters: core defines state and helpers the others use.
		let app = [APP_CORE, APP_VIEWS, APP_ACTIONS].join("\n");
		let page = PAGE
			.replace("/*__HELIX_APP__*/", &app)
			.replace("__HELIX_TOKEN__", token);
		return ("200 OK", "text/html; charset=utf-8", page.into_bytes());
	}

	let ledger = match LocalLedger::open(vault) {
		Ok(l) => l,
		Err(e) => return json_error(&format!("cannot open vault: {e}")),
	};

	let (route_path, query) = match path.split_once('?') {
		Some((p, q)) => (p, q),
		None => (path, ""),
	};
	let q     = param(query, "q").unwrap_or_default();
	let limit = param(query, "limit").and_then(|v| v.parse().ok()).unwrap_or(25usize);

	match route_path {
		"/api/stats" => match ledger.all_entries() {
			Ok(entries) => {
				let body = format!("{{\"documents\":{}}}", entries.len());
				("200 OK", "application/json", body.into_bytes())
			}
			Err(e) => json_error(&format!("{e}")),
		},

		"/api/search" => match ledger.search(&q, limit) {
			Ok(hits) => {
				let items: Vec<String> = hits.iter().map(|h| {
					// A note is not the thing. Searching for a word you wrote
					// about a photograph should return the PHOTOGRAPH, not an
					// opaque annotation:// row.
					let (cid, source, note) = resolve_annotation(&ledger, &h.cid, &h.source);
					format!("{{{},\"snippet\":{},\"viaNote\":{}}}",
						item_fields(&cid, &source), js(&h.snippet), note)
				}).collect();
				let body = format!("{{\"hits\":[{}]}}", items.join(","));
				("200 OK", "application/json", body.into_bytes())
			}
			Err(e) => json_error(&format!("{e}")),
		},

		"/api/traverse" => {
			// The ledger now reserves the seed share internally, so pass the
			// whole budget. Shrinking it here shrank the result too, which is
			// the mistake that made the first version of this page show no hops.
			match ledger.traverse(&q, 2, TraversalMode::Congregate, limit) {
				Ok(nodes) => {
					let seeds = nodes.iter().filter(|n| n.hop == 0).count();
					let items: Vec<String> = nodes.iter().map(|n| {
						// n.y_invoked is the lens this node was REACHED THROUGH,
						// not its name. Once documents carried many lenses it
						// started resolving to "lens:tag:saddle" instead of a
						// filename, so the real source is looked up and the lens
						// is reported separately as the reason.
						let actual = ledger.source_for(&n.x).ok().flatten()
							.unwrap_or_else(|| n.y_invoked.clone());
						let (cid, source, note) =
							resolve_annotation(&ledger, &n.x, &actual);
						// "via" is why this result is here: the shared property
						// that carried the traversal to it.
						let via = n.y_invoked.strip_prefix("lens:")
							.unwrap_or("").to_string();
						format!("{{{},\"hop\":{},\"snippet\":{},\"viaNote\":{},\"via\":{}}}",
							item_fields(&cid, &source), n.hop,
							js(&truncate(&n.z, 240)), note, js(&via))
					}).collect();
					let body = format!("{{\"seeds\":{},\"nodes\":[{}]}}", seeds, items.join(","));
					("200 OK", "application/json", body.into_bytes())
				}
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// OPEN WITH: the real Windows chooser, so a person picks the app the
		// same way they would from Explorer's own menu.
		"/api/openwith" => {
			let cid = param(query, "cid").unwrap_or_default();
			match ledger.source_for(&cid) {
				Ok(Some(source)) => {
					let target = source.replace('/', "\\");
					if !std::path::Path::new(&target).exists() {
						return json_error(&format!("no longer on disk: {target}"));
					}
					match std::process::Command::new("rundll32.exe")
						.arg("shell32.dll,OpenAs_RunDLL")
						.arg(&target)
						.spawn()
					{
						Ok(_) => ("200 OK", "application/json", b"{\"ok\":true}".to_vec()),
						Err(e) => json_error(&format!("{e}")),
					}
				}
				Ok(None) => json_error("no source recorded for that id"),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// THE LIBRARIES: how the vault organises itself.
		//
		// Every kind of shared property, each with the groups it forms. Nothing
		// here was created by hand and no file was moved to make it.
		"/api/groups" => {
			let per = param(query, "per").and_then(|v| v.parse().ok()).unwrap_or(12usize);
			let sections: Vec<String> = LIBRARY_KINDS.iter().filter_map(|(kind, heading)| {
				let groups = ledger.lens_counts(kind, per).ok()?;
				if groups.is_empty() { return None; }
				let items: Vec<String> = groups.iter().map(|(value, count)| format!(
					"{{\"lens\":{},\"value\":{},\"count\":{}}}",
					js(&format!("{kind}:{value}")), js(value), count
				)).collect();
				Some(format!("{{\"kind\":{},\"heading\":{},\"groups\":[{}]}}",
					js(kind), js(heading), items.join(",")))
			}).collect();
			("200 OK", "application/json",
			 format!("{{\"sections\":[{}]}}", sections.join(",")).into_bytes())
		}

		// Everything in one library: the Details view of a group.
		"/api/group" => {
			let lens = param(query, "lens").unwrap_or_default();
			if !LIBRARY_KINDS.iter().any(|(k, _)| lens.starts_with(&format!("{k}:"))) {
				return json_error("not a library");
			}
			match ledger.documents_with_lens(&format!("lens:{lens}"), limit.max(1)) {
				Ok(docs) => {
					let items: Vec<String> = docs.iter()
						.filter(|(_, src)| !src.is_empty() && !src.starts_with("annotation://"))
						.map(|(cid, src)| format!("{{{}}}", item_fields(cid, src)))
						.collect();
					("200 OK", "application/json",
					 format!("{{\"items\":[{}]}}", items.join(",")).into_bytes())
				}
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// CLIMB UP: what this document is a part of.
		//
		// Its lenses, each with how many documents share it, and the siblings
		// reached through the strongest one. A lens shared with nothing is
		// still shown: "the only thing here from that day" is an answer.
		"/api/up" => {
			let cid = param(query, "cid").unwrap_or_default();
			match ledger.lenses_for(&cid) {
				Ok(lenses) => {
					let items: Vec<String> = lenses.iter().map(|(lens, shared)| {
						let pretty = lens.strip_prefix("lens:").unwrap_or(lens);
						let siblings = if *shared > 1 {
							ledger.documents_with_lens(lens, 12).unwrap_or_default()
								.into_iter()
								.filter(|(x, _)| x != &cid)
								.map(|(x, src)| format!(
									"{{\"cid\":{},\"source\":{}}}", js(&x), js(&src)))
								.collect::<Vec<_>>()
						} else { Vec::new() };
						format!(
							"{{\"lens\":{},\"shared\":{},\"siblings\":[{}]}}",
							js(pretty), shared, siblings.join(",")
						)
					}).collect();
					("200 OK", "application/json",
					 format!("{{\"lenses\":[{}]}}", items.join(",")).into_bytes())
				}
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// DESCEND: the parts this document is made of.
		//
		// For a media file that means what is actually inside it: dimensions,
		// when it was taken, what took it. Descending into a photograph should
		// not show a paragraph describing the photograph.
		"/api/down" => {
			let cid = param(query, "cid").unwrap_or_default();

			if let Ok(Some(source)) = ledger.source_for(&cid) {
				let path = std::path::Path::new(&source);
				let ext = path.extension().and_then(|e| e.to_str())
					.unwrap_or("").to_ascii_lowercase();
				if helix_ledger::media_kind(&ext) != "binary" && path.exists() {
					let facts = std::fs::File::open(path).ok().map(|mut f| {
						use std::io::Read;
						let mut head = vec![0u8; 65_536];
						let n = f.read(&mut head).unwrap_or(0);
						head.truncate(n);
						helix_ledger::media_meta::read(&head)
					}).unwrap_or_default();

					if !facts.is_empty() {
						let items: Vec<String> = facts.iter().map(|f| format!(
							"{{\"offset\":0,\"label\":{},\"text\":{},\"groupable\":{}}}",
							js(&f.label), js(&f.value), f.groupable
						)).collect();
						let body = format!(
							"{{\"kind\":\"facts\",\"count\":{},\"parts\":[{}]}}",
							facts.len(), items.join(",")
						);
						return ("200 OK", "application/json", body.into_bytes());
					}
				}
			}

			match ledger.content_for(&cid) {
				Ok(Some(text)) => {
					let (kind, parts) = helix_ledger::parts::split(&text);
					let items: Vec<String> = parts.iter().map(|p| format!(
						"{{\"offset\":{},\"label\":{},\"text\":{}}}",
						p.offset, js(&p.label), js(&truncate(&p.text, 600))
					)).collect();
					let body = format!(
						"{{\"kind\":{},\"count\":{},\"parts\":[{}]}}",
						js(kind.describe()), parts.len(), items.join(",")
					);
					("200 OK", "application/json", body.into_bytes())
				}
				Ok(None) => json_error("no content stored for that id"),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// OPEN the real file.
		//
		// The one guard from the spec: never silently run an executable. A
		// document is opened; anything runnable is revealed in its folder and
		// left for the person to decide about.
		"/api/open" => {
			let cid = param(query, "cid").unwrap_or_default();
			match ledger.source_for(&cid) {
				Ok(Some(source)) => {
					let path = std::path::Path::new(&source);
					if !path.exists() {
						return json_error(&format!("no longer on disk: {source}"));
					}
					let runnable = matches!(
						path.extension().and_then(|e| e.to_str())
							.unwrap_or("").to_ascii_lowercase().as_str(),
						"exe" | "bat" | "cmd" | "com" | "scr" | "ps1" | "msi"
						| "vbs" | "js" | "jar" | "reg" | "lnk"
					);
					let outcome = if runnable { reveal(&source) } else { open(&source) };
					match outcome {
						Ok(()) => ("200 OK", "application/json",
							format!("{{\"ok\":true,\"revealed\":{},\"source\":{}}}",
								runnable, js(&source)).into_bytes()),
						Err(e) => json_error(&format!("{e}")),
					}
				}
				Ok(None) => json_error("no source recorded for that id"),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// THE FILE ITSELF, at the top of the descent.
		//
		// An image should be the image, not a paragraph describing one. This
		// streams the real bytes off disk with a type the browser understands,
		// so a PNG renders and a PDF opens in the viewer.
		"/api/file" => {
			let cid = param(query, "cid").unwrap_or_default();
			match ledger.source_for(&cid) {
				Ok(Some(source)) => match std::fs::read(&source) {
					Ok(bytes) => {
						let ext = std::path::Path::new(&source)
							.extension().and_then(|e| e.to_str())
							.unwrap_or("").to_ascii_lowercase();
						(
							"200 OK",
							// Leaked to a static str because the response type
							// is fixed; the set of types here is closed.
							content_type_for(&ext),
							bytes,
						)
					}
					Err(e) => json_error(&format!("cannot read {source}: {e}")),
				},
				Ok(None) => json_error("no source recorded for that id"),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// What KIND of thing this is, so the interface can show the file rather
		// than a description of it, and offer the right actions.
		"/api/kind" => {
			let cid = param(query, "cid").unwrap_or_default();
			match ledger.source_for(&cid) {
				Ok(Some(source)) => {
					let path = std::path::Path::new(&source);
					let ext = path.extension().and_then(|e| e.to_str())
						.unwrap_or("").to_ascii_lowercase();
					let kind = helix_ledger::media_kind(&ext);
					let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
					let parent = path.parent().and_then(|p| p.to_str()).unwrap_or("");
					let (size, modified) = match std::fs::metadata(path) {
						Ok(m) => (
							m.len(),
							m.modified().ok()
								.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
								.map(|d| d.as_secs()).unwrap_or(0),
						),
						Err(_) => (0, 0),
					};
					let body = format!(
						"{{\"kind\":{},\"ext\":{},\"name\":{},\"folder\":{},\
						  \"size\":{},\"modified\":{},\"exists\":{},\"source\":{}}}",
						js(kind), js(&ext), js(name), js(parent),
						size, modified, path.exists(), js(&source)
					);
					("200 OK", "application/json", body.into_bytes())
				}
				Ok(None) => json_error("no source recorded for that id"),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// A PATH IS A DESTINATION, not a label.
		//
		// Anything that names a place on disk should take you there. This opens
		// Explorer at a folder, or at a file with it selected.
		"/api/reveal" => {
			// Only places the vault already knows about. Accepting a raw path
			// meant the server would open Explorer anywhere on the machine for
			// whoever asked, which is not this endpoint's job.
			let target = if let Some(cid) = param(query, "cid") {
				match ledger.source_for(&cid) {
					Ok(Some(source)) if param(query, "folder").is_some() =>
						std::path::Path::new(&source).parent()
							.map(|p| p.display().to_string()).unwrap_or_default(),
					Ok(Some(source)) => source,
					_ => return json_error("nothing in the vault has that id"),
				}
			} else if let Some(dir) = param(query, "dir") {
				let known = ledger.documents_with_lens(&format!("lens:dir:{dir}"), 1)
					.map(|d| !d.is_empty()).unwrap_or(false);
				if !known {
					return json_error("that folder holds nothing in the vault");
				}
				dir
			} else {
				return json_error("nothing to reveal");
			};
			if target.is_empty() {
				return json_error("nothing to reveal");
			}
			// Explorer mis-reads forward slashes, and lens paths store them.
			let target = target.replace('/', "\\");
			let path = std::path::Path::new(&target);
			if !path.exists() {
				return json_error(&format!("no longer on disk: {target}"));
			}
			let outcome = if path.is_dir() {
				std::process::Command::new("explorer").arg(&target).spawn().map(|_| ())
			} else {
				reveal(&target)
			};
			match outcome {
				Ok(()) => ("200 OK", "application/json",
					format!("{{\"ok\":true,\"path\":{}}}", js(&target)).into_bytes()),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// RENAME. The first thing here that changes a disk.
		//
		// Every check lives in the ledger, which refuses an unsafe name and
		// refuses to overwrite. There is no undo yet, so the interface says so
		// rather than implying one.
		"/api/rename" => {
			let cid = param(query, "cid").unwrap_or_default();
			let name = param(query, "name").unwrap_or_default();
			match ledger.rename_source(&cid, &name) {
				Ok(source) => ("200 OK", "application/json",
					format!("{{\"ok\":true,\"source\":{}}}", js(&source)).into_bytes()),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// What has been written about this file by hand.
		"/api/meta" => {
			let cid = param(query, "cid").unwrap_or_default();
			match ledger.annotations(&cid) {
				Ok(values) => {
					let have: std::collections::HashMap<_, _> = values.into_iter().collect();
					let items: Vec<String> = LocalLedger::ANNOTATION_FIELDS.iter()
						.map(|(key, label)| format!(
							"{{\"field\":{},\"label\":{},\"value\":{}}}",
							js(key), js(label),
							js(have.get(*key).map(String::as_str).unwrap_or(""))
						)).collect();
					("200 OK", "application/json",
					 format!("{{\"fields\":[{}]}}", items.join(",")).into_bytes())
				}
				Err(e) => json_error(&format!("{e}")),
			}
		}

		// Write one. Adding or changing a note is not destructive: the source
		// file is never touched, and an edit replaces rather than accumulates,
		// so this needs no irreversibility warning.
		"/api/annotate" => {
			let cid = param(query, "cid").unwrap_or_default();
			let field = param(query, "field").unwrap_or_default();
			let value = param(query, "value").unwrap_or_default();
			match ledger.annotate(&cid, &field, &value) {
				Ok(()) => ("200 OK", "application/json",
					b"{\"ok\":true}".to_vec()),
				Err(e) => json_error(&format!("{e}")),
			}
		}

		_ => ("404 Not Found", "application/json",
		      b"{\"error\":\"no such endpoint\"}".to_vec()),
	}
}

/// Turn an `annotation://<cid>/<field>` row into the file it describes.
///
/// Annotations are indexed as their own documents so the text is searchable,
/// but a person searching for a word they wrote wants the photograph, not the
/// note. Returns (cid, source, was_a_note).
/// The columns a Details view shows for one thing, as JSON fields without the
/// surrounding braces, so each endpoint adds only what is particular to it.
///
/// One definition, because three endpoints building rows separately is how a
/// listing ends up with a size in one view and none in another.
fn item_fields(cid: &str, source: &str) -> String {
	let path = std::path::Path::new(source);
	let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(source);
	let folder = path.parent().and_then(|p| p.to_str()).unwrap_or("");
	let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
	let (kind, size, previewable) = preview_facts(source);
	let modified = std::fs::metadata(path).ok()
		.and_then(|m| m.modified().ok())
		.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
		.map(|d| d.as_secs()).unwrap_or(0);
	format!(
		"\"cid\":{},\"source\":{},\"name\":{},\"folder\":{},\"ext\":{},\
		 \"kind\":{},\"size\":{},\"modified\":{},\"previewable\":{},\"exists\":{}",
		js(cid), js(source), js(name), js(&folder.replace('\\', "/")), js(&ext),
		js(kind), size, modified, previewable, path.exists()
	)
}

/// Kinds of lens offered as libraries in the navigation pane, in pane order,
/// with the heading each is shown under.
const LIBRARY_KINDS: &[(&str, &str)] = &[
	("kind",  "Libraries"),
	("tag",   "Tags"),
	("shape", "Shape"),
	("taken", "Taken"),
	("camera-model", "Camera"),
	("date",  "Dates mentioned"),
	("dir",   "Folders"),
];

/// Can this be shown as a picture, and is it small enough to be worth
/// inlining? Returns (kind, size, previewable).
///
/// There is no thumbnail CACHE: these are the originals, scaled by the browser.
/// A real implementation would generate and store small copies, or borrow the
/// OS shell's thumbnail providers. The size ceiling is what keeps that honest
/// gap from becoming a slow page.
fn preview_facts(source: &str) -> (&'static str, u64, bool) {
	const INLINE_CEILING: u64 = 12 * 1024 * 1024;
	let path = std::path::Path::new(source);
	let ext = path.extension().and_then(|e| e.to_str())
		.unwrap_or("").to_ascii_lowercase();
	let kind = helix_ledger::media_kind(&ext);
	let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
	let previewable = kind == "image" && size > 0 && size <= INLINE_CEILING;
	(kind, size, previewable)
}

fn resolve_annotation(ledger: &LocalLedger, cid: &str, source: &str)
	-> (String, String, bool)
{
	let Some(rest) = source.strip_prefix("annotation://") else {
		return (cid.to_string(), source.to_string(), false);
	};
	let target = rest.split('/').next().unwrap_or("");
	match ledger.source_for(target) {
		Ok(Some(real)) => (target.to_string(), real, true),
		_ => (cid.to_string(), source.to_string(), true),
	}
}

/// What to tell the browser a file is, so it renders instead of downloading.
fn content_type_for(ext: &str) -> &'static str {
	match ext {
		"png"  => "image/png",
		"jpg" | "jpeg" => "image/jpeg",
		"gif"  => "image/gif",
		"webp" => "image/webp",
		"bmp"  => "image/bmp",
		"svg"  => "image/svg+xml",
		"ico"  => "image/x-icon",
		"avif" => "image/avif",
		"pdf"  => "application/pdf",
		"mp3"  => "audio/mpeg",
		"wav"  => "audio/wav",
		"m4a" | "aac" => "audio/mp4",
		"ogg"  => "audio/ogg",
		"mp4" | "m4v" => "video/mp4",
		"webm" => "video/webm",
		"mov"  => "video/quicktime",
		"txt" | "md" | "log" => "text/plain; charset=utf-8",
		"json" => "application/json",
		"html" | "htm" => "text/html; charset=utf-8",
		_ => "application/octet-stream",
	}
}

/// Open with whatever the OS uses for that type.
fn open(source: &str) -> std::io::Result<()> {
	std::process::Command::new("cmd")
		.args(["/C", "start", "", source])
		.spawn()
		.map(|_| ())
}

/// Show it in Explorer with the file selected, without running it.
fn reveal(source: &str) -> std::io::Result<()> {
	std::process::Command::new("explorer")
		.args(["/select,", source])
		.spawn()
		.map(|_| ())
}

fn json_error(message: &str) -> (&'static str, &'static str, Vec<u8>) {
	("500 Internal Server Error", "application/json",
	 format!("{{\"error\":{}}}", js(message)).into_bytes())
}

fn truncate(text: &str, max: usize) -> String {
	let cleaned: String = text.chars()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect();
	if cleaned.chars().count() <= max { return cleaned; }
	cleaned.chars().take(max).collect::<String>() + "…"
}

/// Minimal JSON string escaping. No serde here: the shapes are tiny and fixed.
fn js(value: &str) -> String {
	let mut out = String::with_capacity(value.len() + 2);
	out.push('"');
	for c in value.chars() {
		match c {
			'"'  => out.push_str("\\\""),
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\t' => out.push_str("\\t"),
			c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
			c => out.push(c),
		}
	}
	out.push('"');
	out
}

fn param(query: &str, key: &str) -> Option<String> {
	for pair in query.split('&') {
		if let Some((k, v)) = pair.split_once('=') {
			if k == key { return Some(url_decode(v)); }
		}
	}
	None
}

fn url_decode(value: &str) -> String {
	let bytes = value.as_bytes();
	let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		match bytes[i] {
			b'+' => { out.push(b' '); i += 1; }
			b'%' if i + 2 < bytes.len() => {
				let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("20");
				out.push(u8::from_str_radix(hex, 16).unwrap_or(b' '));
				i += 3;
			}
			b => { out.push(b); i += 1; }
		}
	}
	String::from_utf8_lossy(&out).into_owned()
}

const PAGE: &str = include_str!("helix-serve.html");
const APP_CORE: &str = include_str!("helix-serve.js");
const APP_VIEWS: &str = include_str!("helix-serve-views.js");
const APP_ACTIONS: &str = include_str!("helix-serve-actions.js");

// Keep the linker from dropping the Read import on some targets.
#[allow(dead_code)]
fn _unused(mut r: impl Read) { let mut b = [0u8; 1]; let _ = r.read(&mut b); }

#[cfg(test)]
mod gate_tests {
	use super::*;

	const PORT: u16 = 8791;
	const TOKEN: &str = "0123456789abcdef0123456789abcdef";
	const HOST: &str = "127.0.0.1:8791";

	fn status(r: Result<(), Reply>) -> &'static str {
		match r { Ok(()) => "ok", Err((s, _, _)) => s }
	}

	#[test]
	fn a_normal_read_from_the_page_is_allowed() {
		assert_eq!(status(gate("GET", "/api/search?q=x", HOST, "", "", PORT, TOKEN)), "ok");
		assert_eq!(status(gate("GET", "/", "localhost:8791", "", "", PORT, TOKEN)), "ok");
	}

	#[test]
	fn a_forged_rename_from_an_img_tag_is_refused() {
		// <img src="http://127.0.0.1:8791/api/rename?..."> sends a GET with no token.
		let r = gate("GET", "/api/rename?cid=a&name=b", HOST, "", "", PORT, TOKEN);
		assert!(status(r).starts_with("405"));
	}

	#[test]
	fn a_post_without_the_token_is_refused() {
		let r = gate("POST", "/api/annotate?cid=a", HOST, "", "", PORT, TOKEN);
		assert!(status(r).starts_with("403"));
		let wrong = gate("POST", "/api/annotate?cid=a", HOST, "", "deadbeef", PORT, TOKEN);
		assert!(status(wrong).starts_with("403"));
	}

	#[test]
	fn a_post_with_the_token_is_allowed() {
		let r = gate("POST", "/api/rename?cid=a&name=b", HOST,
			"http://127.0.0.1:8791", TOKEN, PORT, TOKEN);
		assert_eq!(status(r), "ok");
	}

	#[test]
	fn another_site_cannot_call_in_even_with_a_guessed_token() {
		let r = gate("POST", "/api/rename?cid=a", HOST,
			"https://evil.example", TOKEN, PORT, TOKEN);
		assert!(status(r).starts_with("403"));
	}

	#[test]
	fn dns_rebinding_is_refused_by_host() {
		// A hostile domain resolving to 127.0.0.1 still sends its own name.
		let r = gate("GET", "/api/search?q=x", "evil.example:8791", "", "", PORT, TOKEN);
		assert!(status(r).starts_with("403"));
		let other_port = gate("GET", "/", "127.0.0.1:9999", "", "", PORT, TOKEN);
		assert!(status(other_port).starts_with("403"));
	}

	#[test]
	fn launching_programs_needs_the_token_too() {
		for route in ["/api/open?cid=a", "/api/openwith?cid=a", "/api/reveal?cid=a"] {
			assert!(status(gate("GET", route, HOST, "", "", PORT, TOKEN)).starts_with("405"),
				"{route} must not be reachable by a plain link");
			assert!(status(gate("POST", route, HOST, "", "", PORT, TOKEN)).starts_with("403"),
				"{route} must not run without the token");
			assert_eq!(status(gate("POST", route, HOST, "", TOKEN, PORT, TOKEN)), "ok");
		}
	}

	#[test]
	fn odd_methods_are_refused() {
		for m in ["DELETE", "PUT", "OPTIONS", ""] {
			assert!(status(gate(m, "/api/search", HOST, "", "", PORT, TOKEN)).starts_with("405"),
				"{m:?} should be refused");
		}
	}

	#[test]
	fn tokens_are_long_unique_and_hex() {
		let a = session_token();
		let b = session_token();
		assert_eq!(a.len(), 32);
		assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
		assert_ne!(a, b, "two runs must not share a secret");
	}

	#[test]
	fn the_comparison_rejects_prefixes_and_lengths() {
		assert!(constant_time_eq(b"abc", b"abc"));
		assert!(!constant_time_eq(b"abc", b"abd"));
		assert!(!constant_time_eq(b"ab", b"abc"));
		assert!(!constant_time_eq(b"", b"abc"));
	}
}
