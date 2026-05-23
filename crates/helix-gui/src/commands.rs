//! Tauri IPC command bridge.
//!
//! Every command opens a fresh `LocalLedger` (rusqlite::Connection is !Send;
//! sync Tauri commands execute on a dedicated thread so this is safe).
//! The vault path is supplied by the frontend on every call so commands are
//! stateless — no shared Rust state needed.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;

use helix_identity::HelixIdentity;
use helix_ledger::{ConnectionRecord, ConnectionStatus, LocalLedger, SearchHit};
use helix_publish::{
    BlueskyAdapter, ConnectedAccount, MastodonAdapter, Platform, PublishRequest,
    PublisherAdapter, TOKEN_REFRESH_SLACK_MS,
};
use helix_sync::SyncServer;

// ── Helpers ───────────────────────────────────────────────────────────────────

fn open_ledger(vault: &str) -> Result<LocalLedger, String> {
    let path = PathBuf::from(vault);
    let identity = HelixIdentity::load_or_create(&path).map_err(|e| e.to_string())?;
    LocalLedger::open_with_salt(&path, *identity.cid_salt()).map_err(|e| e.to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

// ── DTOs ─────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct SearchHitDto {
    pub cid:     String,
    pub source:  String,
    pub snippet: String,
    pub matches: usize,
}

impl From<SearchHit> for SearchHitDto {
    fn from(h: SearchHit) -> Self {
        Self { cid: h.cid, source: h.source, snippet: h.snippet, matches: h.matches }
    }
}

#[derive(Serialize)]
pub struct ManifestRowDto {
    pub y:            String,
    pub x:            String,
    pub timestamp_ms: i64,
}

#[derive(Serialize)]
pub struct TraverseNodeDto {
    pub y_invoked: String,
    pub x:         String,
    pub z:         String,
    pub hop:       usize,
}

#[derive(Serialize)]
pub struct StatsDto {
    pub vault:   String,
    pub handle:  String,
    pub entries: usize,
}

#[derive(Serialize)]
pub struct SyncSessionDto {
    pub qr_json:  String,
    pub qr_ascii: String,
    pub port:     u16,
}

#[derive(Serialize)]
pub struct BookmarkDto {
    pub x: String,
    pub z: String,
}

// ── Commands ──────────────────────────────────────────────────────────────────

/// Return the vault's helix: identity handle.
#[tauri::command]
pub fn cmd_identity(vault: String) -> Result<String, String> {
    let path = PathBuf::from(&vault);
    let identity = HelixIdentity::load_or_create(&path).map_err(|e| e.to_string())?;
    Ok(identity.handle().to_string())
}

/// Return entry count and basic vault stats.
#[tauri::command]
pub fn cmd_stats(vault: String) -> Result<StatsDto, String> {
    let path = PathBuf::from(&vault);
    let identity = HelixIdentity::load_or_create(&path).map_err(|e| e.to_string())?;
    let handle = identity.handle().to_string();
    let ledger = LocalLedger::open_with_salt(&path, *identity.cid_salt())
        .map_err(|e| e.to_string())?;
    let entries = ledger.all_entries().map_err(|e| e.to_string())?.len();
    Ok(StatsDto { vault, handle, entries })
}

/// Full-text search the local ledger.
#[tauri::command]
pub fn cmd_search(vault: String, query: String, limit: usize) -> Result<Vec<SearchHitDto>, String> {
    let ledger = open_ledger(&vault)?;
    let hits = ledger.search(&query, limit).map_err(|e| e.to_string())?;
    Ok(hits.into_iter().map(SearchHitDto::from).collect())
}

/// O(1) namespace prefix search using the hot manifold.
#[tauri::command]
pub fn cmd_hot_search(vault: String, prefix: String, limit: usize) -> Result<Vec<String>, String> {
    let ledger = open_ledger(&vault)?;
    Ok(ledger.hot_search(&prefix, limit))
}

/// Pointer rows newer than `since_ms` — for timeline / insight view.
#[tauri::command]
pub fn cmd_manifest_since(vault: String, since_ms: i64) -> Result<Vec<ManifestRowDto>, String> {
    let ledger = open_ledger(&vault)?;
    let rows = ledger.manifest_since(since_ms).map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|(y, x, ts)| ManifestRowDto { y, x, timestamp_ms: ts }).collect())
}

/// Graph traversal from FTS5 seed — for insight graph view.
#[tauri::command]
pub fn cmd_traverse(
    vault: String,
    query: String,
    depth: usize,
    limit: usize,
) -> Result<Vec<TraverseNodeDto>, String> {
    use helix_core::TraversalMode;
    let ledger = open_ledger(&vault)?;
    let nodes = ledger
        .traverse(&query, depth, TraversalMode::Congregate, limit)
        .map_err(|e| e.to_string())?;
    Ok(nodes
        .into_iter()
        .map(|n| TraverseNodeDto { y_invoked: n.y_invoked, x: n.x, z: n.z, hop: n.hop })
        .collect())
}

/// Ingest a local file or directory into the vault.
#[tauri::command]
pub fn cmd_ingest_path(vault: String, path: String) -> Result<usize, String> {
    let ledger = open_ledger(&vault)?;

    // Whitelist enforcement: path must be under a whitelisted folder.
    let whitelist = ledger.get_whitelist().map_err(|e| e.to_string())?;
    let effective_whitelist = if whitelist.is_empty() { default_whitelist() } else { whitelist };
    let p = std::path::Path::new(&path);
    let p_canon = p.canonicalize().map_err(|e| format!("cannot resolve path: {e}"))?;

    let allowed = effective_whitelist.iter().any(|w| {
        let w_path = std::path::Path::new(w);
        if let Ok(w_canon) = w_path.canonicalize() {
            p_canon.starts_with(&w_canon)
        } else {
            p_canon.starts_with(w_path)
        }
    });
    if !allowed {
        return Err(format!("path is outside whitelisted folders: {path}"));
    }

    // Blacklist check: reject if any pattern matches.
    let blacklist = ledger.get_blacklist().map_err(|e| e.to_string())?;
    let blocked = blacklist.iter().any(|b| {
        if b.contains('*') {
            let suffix = b.trim_start_matches('*').trim_start_matches('.');
            path.ends_with(suffix)
        } else {
            let b_path = std::path::Path::new(b);
            if let Ok(b_canon) = b_path.canonicalize() {
                p_canon.starts_with(&b_canon)
            } else {
                p_canon.starts_with(b_path)
            }
        }
    });
    if blocked {
        return Err(format!("path is blacklisted: {path}"));
    }

    let ts = now_ms();
    let entries = ledger.ingest_path(PathBuf::from(&path)).map_err(|e| e.to_string())?;
    let _ = ledger.ingest_text(format!("helix:command/ingest/{ts}"), path);
    Ok(entries.len())
}

/// Publish text to Bluesky.
#[tauri::command]
pub fn cmd_publish_bluesky(vault: String, handle: String, text: String) -> Result<String, String> {
    let ledger = open_ledger(&vault)?;
    let adapter = BlueskyAdapter::new(None);
    let account = resolve_bluesky_account(&ledger, &adapter, &handle)?;
    let receipt = adapter
        .publish(&account, &PublishRequest { text: text.clone(), media_refs: vec![] })
        .map_err(|e| e.to_string())?;
    let ts = now_ms();
    let payload = format!(
        "event=social_publish_sent platform=bluesky handle={} post_id={} permalink={}",
        account.handle, receipt.post_id, receipt.permalink
    );
    let _ = ledger.ingest_text(
        format!("social://bluesky/publish/{}/{}", account.handle, receipt.post_id),
        payload,
    );
    let _ = ledger.ingest_text(format!("helix:command/publish/bluesky/{ts}"), text);
    Ok(receipt.permalink)
}

/// Publish text to Mastodon.
#[tauri::command]
pub fn cmd_publish_mastodon(
    vault:    String,
    instance: String,
    handle:   String,
    text:     String,
) -> Result<String, String> {
    let ledger = open_ledger(&vault)?;
    let instance_domain = instance.trim_start_matches("https://").trim_start_matches("http://");
    let full_handle = format!("{handle}@{instance_domain}");
    let stored = ledger
        .get_connection("mastodon", &full_handle)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("no Mastodon connection for {full_handle}"))?;
    let account = ConnectedAccount {
        platform:       Platform::Mastodon,
        handle:         stored.handle.clone(),
        scopes:         vec![],
        did:            Some(stored.did.clone()),
        access_jwt:     Some(stored.access_jwt.clone()),
        refresh_jwt:    stored.refresh_jwt.clone(),
        expires_at_ms:  stored.expires_at_ms,
        connected_at_ms: now_ms() as u128,
    };
    let adapter = MastodonAdapter::new(instance_domain, Some(stored.access_jwt));
    let receipt = adapter
        .publish(&account, &PublishRequest { text: text.clone(), media_refs: vec![] })
        .map_err(|e| e.to_string())?;
    let ts = now_ms();
    let payload = format!(
        "event=social_publish_sent platform=mastodon handle={full_handle} post_id={} permalink={}",
        receipt.post_id, receipt.permalink
    );
    let _ = ledger.ingest_text(
        format!("social://mastodon/{instance_domain}/publish/{handle}/{}", receipt.post_id),
        payload,
    );
    let _ = ledger.ingest_text(format!("helix:command/publish/mastodon/{ts}"), text);
    Ok(receipt.permalink)
}

/// Connect a Bluesky account (store credentials in ledger).
#[tauri::command]
pub fn cmd_connect_bluesky(
    vault:        String,
    handle:       String,
    app_password: String,
) -> Result<String, String> {
    let ledger = open_ledger(&vault)?;
    let adapter = BlueskyAdapter::new(Some(app_password));
    let account = adapter.connect(&handle).map_err(|e| e.to_string())?;
    let conn = ConnectionRecord {
        platform:      "bluesky".to_string(),
        handle:        account.handle.clone(),
        did:           account.did.clone().unwrap_or_default(),
        access_jwt:    account.access_jwt.clone().unwrap_or_default(),
        refresh_jwt:   account.refresh_jwt.clone(),
        expires_at_ms: account.expires_at_ms,
        updated_at_ms: now_ms(),
        status:        Default::default(),
    };
    ledger.save_connection(&conn).map_err(|e| e.to_string())?;
    let payload = format!(
        "event=social_connect platform=bluesky handle={} did={}",
        account.handle,
        account.did.unwrap_or_default()
    );
    let _ = ledger.ingest_text(format!("social://bluesky/connect/{handle}"), payload);
    Ok(format!("connected as {handle}"))
}

/// Connect a Mastodon account (store credentials in ledger).
#[tauri::command]
pub fn cmd_connect_mastodon(
    vault:        String,
    instance:     String,
    handle:       String,
    access_token: String,
) -> Result<String, String> {
    let ledger = open_ledger(&vault)?;
    let instance_domain = instance.trim_start_matches("https://").trim_start_matches("http://");
    let adapter = MastodonAdapter::new(instance_domain, Some(access_token.clone()));
    let account = adapter.connect(&handle).map_err(|e| e.to_string())?;
    let full_handle = format!("{}@{}", account.handle, instance_domain);
    let conn = ConnectionRecord {
        platform:      "mastodon".to_string(),
        handle:        full_handle.clone(),
        did:           instance_domain.to_string(),
        access_jwt:    account.access_jwt.unwrap_or_default(),
        refresh_jwt:   None,
        expires_at_ms: account.expires_at_ms,
        updated_at_ms: now_ms(),
        status:        Default::default(),
    };
    ledger.save_connection(&conn).map_err(|e| e.to_string())?;
    let payload = format!(
        "event=social_connect platform=mastodon instance={instance_domain} handle={full_handle}"
    );
    let _ = ledger.ingest_text(
        format!("social://mastodon/{instance_domain}/connect/{}", account.handle),
        payload,
    );
    Ok(format!("connected as {full_handle}"))
}

/// Archive a Bluesky post into the vault.
#[tauri::command]
pub fn cmd_archive_bluesky(
    vault:      String,
    handle:     String,
    remote_id:  String,
    source_uri: String,
    note:       String,
    owned:      bool,
) -> Result<String, String> {
    use helix_ingest::{BlueskyIngestAdapter, SocialIngestAdapter};
    let ledger = open_ledger(&vault)?;
    let adapter = BlueskyIngestAdapter;
    let record = if owned {
        adapter.archive_owned(&handle, &remote_id, &note).map_err(|e| e.to_string())?
    } else {
        adapter.archive_lens(&handle, &source_uri, &note).map_err(|e| e.to_string())?
    };
    let mode = if owned { "owned" } else { "lens" };
    let payload = format!(
        "event=social_archive platform=bluesky mode={mode} handle={} remote_id={} source_uri={} note={}",
        record.handle, record.remote_id, record.source_uri, record.note
    );
    let _ = ledger.ingest_text(
        format!("social://bluesky/archive/{}/{}", record.handle, record.remote_id),
        payload,
    );
    Ok(record.remote_id)
}

/// Archive a Mastodon post into the vault.
#[tauri::command]
pub fn cmd_archive_mastodon(
    vault:      String,
    instance:   String,
    handle:     String,
    remote_id:  String,
    source_uri: String,
    note:       String,
    owned:      bool,
) -> Result<String, String> {
    use helix_ingest::{MastodonIngestAdapter, SocialIngestAdapter};
    let instance_domain =
        instance.trim_start_matches("https://").trim_start_matches("http://").to_string();
    let ledger = open_ledger(&vault)?;
    let adapter = MastodonIngestAdapter { instance: instance_domain.clone() };
    let record = if owned {
        adapter.archive_owned(&handle, &remote_id, &note).map_err(|e| e.to_string())?
    } else {
        adapter.archive_lens(&handle, &source_uri, &note).map_err(|e| e.to_string())?
    };
    let mode = if owned { "owned" } else { "lens" };
    let payload = format!(
        "event=social_archive platform=mastodon mode={mode} handle={} remote_id={} source_uri={} note={}",
        record.handle, record.remote_id, record.source_uri, record.note
    );
    let _ = ledger.ingest_text(
        format!(
            "social://mastodon/{}/{}/archive/{}",
            instance_domain, record.handle, record.remote_id
        ),
        payload,
    );
    Ok(record.remote_id)
}

/// Generate a QR code for device sync — spawns the server on a background
/// thread and returns the QR JSON + ASCII art immediately.
#[tauri::command]
pub fn cmd_sync_qr(vault: String) -> Result<SyncSessionDto, String> {
    let server   = SyncServer::bind().map_err(|e| e.to_string())?;
    let qr_json  = server.qr_json().map_err(|e| e.to_string())?;
    let qr_ascii = server.qr_ascii().map_err(|e| e.to_string())?;
    let port     = server.port();

    // Extract path + salt before moving server into the thread.
    let ledger = open_ledger(&vault)?;
    let root   = ledger.root().to_path_buf();
    let salt   = *ledger.cid_salt();
    std::thread::spawn(move || { let _ = server.serve_one(root, salt); });

    Ok(SyncSessionDto { qr_json, qr_ascii, port })
}

/// Add a bookmark (manifold point: y="bookmark://{name}", z=command).
#[tauri::command]
pub fn cmd_bookmark_add(vault: String, name: String, command: String) -> Result<(), String> {
    let ledger = open_ledger(&vault)?;
    ledger.ingest_text(format!("bookmark://{name}"), &command).map_err(|e| e.to_string())?;
    let ts = now_ms();
    let _ = ledger.ingest_text(format!("helix:command/bookmark/add/{ts}"), format!("{name} = {command}"));
    Ok(())
}

/// List all bookmarks — y-axis helix slice at bookmark:// prefix.
#[tauri::command]
pub fn cmd_bookmark_list(vault: String, limit: usize) -> Result<Vec<BookmarkDto>, String> {
    let ledger = open_ledger(&vault)?;
    let xs = ledger.hot_search("bookmark://", limit);
    let pairs = ledger.content_for_xs(&xs).map_err(|e| e.to_string())?;
    Ok(pairs.into_iter().map(|(x, z)| BookmarkDto { x, z }).collect())
}

/// Command history — y-axis helix slice at helix:command/ prefix.
#[tauri::command]
pub fn cmd_command_history(
    vault:  String,
    prefix: String,
    limit:  usize,
) -> Result<Vec<ManifestRowDto>, String> {
    let ledger = open_ledger(&vault)?;
    let ns_prefix = if prefix.is_empty() {
        "helix:command/".to_string()
    } else {
        format!("helix:command/{prefix}/")
    };
    let rows = ledger.manifest_since(0).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter(|(y, _, _)| y.starts_with(&ns_prefix))
        .take(limit)
        .map(|(y, x, ts)| ManifestRowDto { y, x, timestamp_ms: ts })
        .collect())
}

// ── Connections Hub ───────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct ConnectionDto {
    pub platform:      String,
    pub handle:        String,
    pub did:           String,
    pub status:        String,
    pub expires_at_ms: i64,
    pub updated_at_ms: i64,
}

/// Return all stored platform connections with computed status.
#[tauri::command]
pub fn cmd_list_connections(vault: String) -> Result<Vec<ConnectionDto>, String> {
    let ledger = open_ledger(&vault)?;
    let now    = now_ms();
    let recs   = ledger.list_connections().map_err(|e| e.to_string())?;
    Ok(recs.into_iter().map(|r| {
        let status = if r.status == ConnectionStatus::Blacklisted {
            "blacklisted"
        } else if r.access_jwt.is_empty() {
            "disconnected"
        } else if now < r.expires_at_ms {
            "connected"
        } else {
            "disconnected"
        };
        ConnectionDto {
            platform:      r.platform,
            handle:        r.handle,
            did:           r.did,
            status:        status.to_string(),
            expires_at_ms: r.expires_at_ms,
            updated_at_ms: r.updated_at_ms,
        }
    }).collect())
}

// ── Whitelist / Blacklist ─────────────────────────────────────────────────────

/// Return whitelisted local paths; returns OS default user folders if none stored.
#[tauri::command]
pub fn cmd_get_whitelist(vault: String) -> Result<Vec<String>, String> {
    let ledger  = open_ledger(&vault)?;
    let stored  = ledger.get_whitelist().map_err(|e| e.to_string())?;
    if stored.is_empty() { Ok(default_whitelist()) } else { Ok(stored) }
}

/// Persist a new whitelist.
#[tauri::command]
pub fn cmd_set_whitelist(vault: String, paths: Vec<String>) -> Result<(), String> {
    let ledger = open_ledger(&vault)?;
    ledger.set_whitelist(&paths).map_err(|e| e.to_string())
}

/// Return user-defined blacklist patterns.
#[tauri::command]
pub fn cmd_get_blacklist(vault: String) -> Result<Vec<String>, String> {
    let ledger = open_ledger(&vault)?;
    ledger.get_blacklist().map_err(|e| e.to_string())
}

/// Persist a new blacklist.
#[tauri::command]
pub fn cmd_set_blacklist(vault: String, patterns: Vec<String>) -> Result<(), String> {
    let ledger = open_ledger(&vault)?;
    ledger.set_blacklist(&patterns).map_err(|e| e.to_string())
}

// ── Vault UI lock ─────────────────────────────────────────────────────────────

/// Returns true if vault UI lock is enabled.
#[tauri::command]
pub fn cmd_vault_lock_enabled(vault: String) -> Result<bool, String> {
    let ledger = open_ledger(&vault)?;
    Ok(ledger.vault_lock_enabled())
}

/// Enable vault UI lock with a master password (minimum 4 characters).
#[tauri::command]
pub fn cmd_vault_set_lock(vault: String, password: String) -> Result<(), String> {
    if password.len() < 4 {
        return Err("password must be at least 4 characters".into());
    }
    let ledger = open_ledger(&vault)?;
    ledger.vault_set_lock(&password).map_err(|e| e.to_string())
}

/// Verify a password against the stored vault lock verifier.
#[tauri::command]
pub fn cmd_vault_verify_password(vault: String, password: String) -> Result<bool, String> {
    let ledger = open_ledger(&vault)?;
    Ok(ledger.vault_verify_password(&password))
}

/// Remove the vault UI lock.
#[tauri::command]
pub fn cmd_vault_clear_lock(vault: String) -> Result<(), String> {
    let ledger = open_ledger(&vault)?;
    ledger.vault_clear_lock().map_err(|e| e.to_string())
}

// ── Oracle commands ───────────────────────────────────────────────────────────

use helix_oracle::{ask_oracle, oracle_available, parse_nl_query, OracleAnswer, ParsedQuery};

#[derive(Serialize)]
pub struct ParsedQueryDto {
    pub fts_terms: String,
    pub scope:     Option<String>,
    pub since_ms:  i64,
    pub until_ms:  i64,
    pub mode:      String,
    pub original:  String,
}

impl From<ParsedQuery> for ParsedQueryDto {
    fn from(q: ParsedQuery) -> Self {
        Self {
            fts_terms: q.fts_terms,
            scope:     q.scope,
            since_ms:  q.since_ms,
            until_ms:  q.until_ms,
            mode:      format!("{:?}", q.mode),
            original:  q.original,
        }
    }
}

#[derive(Serialize)]
pub struct OracleAnswerDto {
    pub answer:      String,
    pub source_cids: Vec<String>,
    pub model:       String,
    pub confidence:  f64,
    /// Raw FTS5 hits that seeded the oracle context (always present).
    pub hits:        Vec<SearchHitDto>,
}

/// Probe whether Ollama is available at localhost:11434.
#[tauri::command]
pub fn cmd_oracle_available() -> bool {
    oracle_available()
}

/// Parse a natural-language query into FTS5 terms + scope/date filters.
///
/// Always succeeds — no I/O, no Ollama required.
#[tauri::command]
pub fn cmd_nl_search(
    vault:  String,
    query:  String,
    limit:  usize,
) -> Result<Vec<SearchHitDto>, String> {
    let parsed = parse_nl_query(&query);
    let ledger = open_ledger(&vault)?;
    let scope  = parsed.scope.as_deref().unwrap_or("");
    let hits = ledger
        .search_since(&parsed.fts_terms, parsed.since_ms, scope, limit)
        .map_err(|e| e.to_string())?;
    Ok(hits.into_iter().map(SearchHitDto::from).collect())
}

/// Ask the oracle a question grounded entirely in the vault.
///
/// Runs NL search for context, then synthesizes with Ollama.
/// Falls back to raw FTS5 hits (no synthesis) when Ollama is unavailable.
#[tauri::command]
pub fn cmd_oracle_ask(
    vault:    String,
    question: String,
    limit:    usize,
) -> Result<OracleAnswerDto, String> {
    let parsed  = parse_nl_query(&question);
    let ledger  = open_ledger(&vault)?;
    let scope   = parsed.scope.as_deref().unwrap_or("");
    // Fetch more context than we surface to give the oracle signal density
    let raw_hits = ledger
        .search_since(&parsed.fts_terms, parsed.since_ms, scope, limit.max(13))
        .map_err(|e| e.to_string())?;

    let hit_dtos: Vec<SearchHitDto> = raw_hits.iter().map(|h| SearchHitDto {
        cid:     h.cid.clone(),
        source:  h.source.clone(),
        snippet: h.snippet.clone(),
        matches: h.matches,
    }).collect();

    // Attempt oracle synthesis
    let context: Vec<(&str, &str)> = raw_hits
        .iter()
        .take(limit.max(8))
        .map(|h| (h.cid.as_str(), h.snippet.as_str()))
        .collect();

    match ask_oracle(&question, &context) {
        Ok(ans) => Ok(OracleAnswerDto {
            answer:      ans.answer,
            source_cids: ans.source_cids,
            model:       ans.model,
            confidence:  ans.confidence,
            hits:        hit_dtos,
        }),
        Err(_) => {
            // Graceful fallback: return hits with a note that synthesis is unavailable
            Ok(OracleAnswerDto {
                answer:      String::new(),
                source_cids: vec![],
                model:       String::new(),
                confidence:  0.0,
                hits:        hit_dtos,
            })
        }
    }
}

// ── Node metadata ────────────────────────────────────────────────────────────

/// Retrieve all stored metadata for a vault node (keys: tags, notes, …).
#[tauri::command]
pub fn cmd_get_node_meta(vault: String, cid: String) -> Result<HashMap<String, String>, String> {
    let ledger = open_ledger(&vault)?;
    ledger.get_node_meta(&cid).map_err(|e| e.to_string())
}

/// Persist a single metadata key/value for a vault node.
#[tauri::command]
pub fn cmd_set_node_meta(
    vault: String,
    cid:   String,
    key:   String,
    value: String,
) -> Result<(), String> {
    let ledger = open_ledger(&vault)?;
    ledger.set_node_meta(&cid, &key, &value).map_err(|e| e.to_string())
}

// ── Internal helpers ──────────────────────────────────────────────────────────

fn default_whitelist() -> Vec<String> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    if home.is_empty() {
        return vec![];
    }
    let base = std::path::Path::new(&home);
    let mut paths = vec![home.clone()];
    for folder in &["Desktop", "Downloads", "Documents", "Pictures", "Music", "Videos"] {
        paths.push(base.join(folder).to_string_lossy().into_owned());
    }
    paths
}

fn resolve_bluesky_account(
    ledger:  &LocalLedger,
    adapter: &BlueskyAdapter,
    handle:  &str,
) -> Result<ConnectedAccount, String> {
    let now = now_ms();
    if let Ok(Some(stored)) = ledger.get_connection("bluesky", handle) {
        if now < stored.expires_at_ms - TOKEN_REFRESH_SLACK_MS {
            return Ok(ConnectedAccount {
                platform:        Platform::Bluesky,
                handle:          stored.handle,
                scopes:          vec!["write:post".to_string(), "read:post".to_string()],
                did:             Some(stored.did),
                access_jwt:      Some(stored.access_jwt),
                refresh_jwt:     stored.refresh_jwt,
                expires_at_ms:   stored.expires_at_ms,
                connected_at_ms: now as u128,
            });
        }
        if let Some(ref rt) = stored.refresh_jwt {
            if let Ok(refreshed) = adapter.refresh_session(rt) {
                let conn = ConnectionRecord {
                    platform:      "bluesky".to_string(),
                    handle:        refreshed.handle.clone(),
                    did:           refreshed.did.clone().unwrap_or_default(),
                    access_jwt:    refreshed.access_jwt.clone().unwrap_or_default(),
                    refresh_jwt:   refreshed.refresh_jwt.clone(),
                    expires_at_ms: refreshed.expires_at_ms,
                    updated_at_ms: now,
                    status:        Default::default(),
                };
                let _ = ledger.save_connection(&conn);
                return Ok(refreshed);
            }
        }
    }
    adapter.connect(handle).map_err(|e| e.to_string())
}
