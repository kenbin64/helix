//! Local HELIX CLI for on-machine ingest/search testing.
//!
//! This binary is intentionally small and stable while the full desktop shell
//! and runtime integrations are phased in.

use std::env;
use std::path::{Path, PathBuf};

use helix_identity::HelixIdentity;
use helix_ingest::{ArchiveMode, BlueskyIngestAdapter, MastodonIngestAdapter, SocialIngestAdapter};
use helix_core::{IntegrityState, TraversalMode};
use helix_eval::{evaluate, Choice};
use helix_ledger::{ConnectionRecord, LocalLedger, SearchHit};
use helix_provenance::{AnchorStatus, ProvenanceStore};
use helix_publish::{BlueskyAdapter, ConnectedAccount, compute_huid, MastodonAdapter, Platform, PublishRequest, PublisherAdapter, TOKEN_REFRESH_SLACK_MS};
use helix_sync::{parse_qr_target, push_delta, SyncServer};

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_help();
        return Ok(());
    };

    match cmd.as_str() {
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        "identity" => {
            let opts = parse_common_flags(args.collect())?;
            let identity = HelixIdentity::load_or_create(&opts.vault).map_err(|e| e.to_string())?;
            println!("{}", identity.handle());
            Ok(())
        }
        "ingest" => {
            let path = args.next().ok_or_else(|| "missing <path> for ingest".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let vault = opts.vault;
            let ledger = open_ledger(&vault)?;
            let entries = ledger.ingest_path(PathBuf::from(&path)).map_err(|e| e.to_string())?;
            log_command(&ledger, "ingest", &path);
            println!("ingested {} entries into {}", entries.len(), ledger.root().display());
            Ok(())
        }
        "search" => {
            let query = args.next().ok_or_else(|| "missing <query> for search".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let vault = opts.vault;
            let limit = opts.limit;
            let ledger = open_ledger(&vault)?;
            log_command(&ledger, "search", &query);
            let hits = ledger.search(&query, limit).map_err(|e| e.to_string())?;
            if opts.json {
                print_hits_json(&hits);
                return Ok(());
            }
            if hits.is_empty() {
                println!("no matches");
                return Ok(());
            }
            for (i, hit) in hits.iter().enumerate() {
                println!("{}. [{}] {}", i + 1, hit.matches, hit.source);
                println!("   cid: {}", hit.cid);
                println!("   {}", hit.snippet);
            }
            Ok(())
        }
        "stats" => {
            let opts = parse_common_flags(args.collect())?;
            let vault = opts.vault;
            let ledger = open_ledger(&vault)?;
            let entries = ledger.all_entries().map_err(|e| e.to_string())?;
            println!("vault: {}", ledger.root().display());
            println!("entries: {}", entries.len());
            Ok(())
        }
        "connect-bluesky" => {
            let handle = args
                .next()
                .ok_or_else(|| "missing <handle> for connect-bluesky".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let adapter = BlueskyAdapter::new(opts.app_password.clone());
            let account = adapter.connect(&handle).map_err(|e| e.to_string())?;
            let conn = ConnectionRecord {
                platform: "bluesky".to_string(),
                handle: account.handle.clone(),
                did: account.did.clone().unwrap_or_default(),
                access_jwt: account.access_jwt.clone().unwrap_or_default(),
                refresh_jwt: account.refresh_jwt.clone(),
                expires_at_ms: account.expires_at_ms,
                updated_at_ms: now_ms() as i64,
                status: Default::default(),
            };
            ledger.save_connection(&conn).map_err(|e| e.to_string())?;
            let payload = format!(
                "event=social_connect platform=bluesky handle={} did={} scopes={} connected_at_ms={}",
                account.handle,
                account.did.clone().unwrap_or_else(|| "unknown".to_string()),
                account.scopes.join(","),
                account.connected_at_ms
            );
            let _ = ledger
                .ingest_text(format!("social://bluesky/connect/{}", account.handle), payload)
                .map_err(|e| e.to_string())?;
            println!("connected bluesky account {}", account.handle);
            Ok(())
        }
        "publish-bluesky" => {
            let handle = args
                .next()
                .ok_or_else(|| "missing <handle> for publish-bluesky".to_string())?;
            let text = args
                .next()
                .ok_or_else(|| "missing <text> for publish-bluesky".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let adapter = BlueskyAdapter::new(opts.app_password.clone());
            let queued_id = format!("queued-{}", now_ms());
            let queued_payload = format!(
                "event=social_publish_queued platform=bluesky handle={} queued_id={} text={}",
                handle, queued_id, text
            );
            let _ = ledger
                .ingest_text(
                    format!("social://bluesky/publish/{}/{}", handle, queued_id),
                    queued_payload,
                )
                .map_err(|e| e.to_string())?;

            let account = match resolve_bluesky_account(&ledger, &adapter, &handle) {
                Ok(a) => a,
                Err(err) => {
                    let fail_payload = format!(
                        "event=social_publish_failed platform=bluesky handle={} queued_id={} error={}",
                        handle, queued_id, sanitize_text(&err)
                    );
                    let _ = ledger
                        .ingest_text(
                            format!("social://bluesky/publish/{}/failed-{}", handle, queued_id),
                            fail_payload,
                        )
                        .map_err(|e| e.to_string())?;
                    return Err(err);
                }
            };
            let receipt = match adapter.publish(
                &account,
                &PublishRequest {
                    text: text.clone(),
                    media_refs: vec![],
                },
            ) {
                Ok(receipt) => receipt,
                Err(err) => {
                    let fail_payload = format!(
                        "event=social_publish_failed platform=bluesky handle={} queued_id={} error={}",
                        handle,
                        queued_id,
                        sanitize_text(&err.to_string())
                    );
                    let _ = ledger
                        .ingest_text(
                            format!("social://bluesky/publish/{}/failed-{}", handle, queued_id),
                            fail_payload,
                        )
                        .map_err(|e| e.to_string())?;
                    return Err(err.to_string());
                }
            };

            let huid = compute_huid(ledger.cid_salt(), text.trim());
            let payload = format!(
                "event=social_publish_sent platform=bluesky handle={} queued_id={} post_id={} permalink={} huid={} text={}",
                account.handle, queued_id, receipt.post_id, receipt.permalink, huid, text
            );
            let _ = ledger
                .ingest_text(
                    format!("social://bluesky/publish/{}/{}", account.handle, receipt.post_id),
                    payload,
                )
                .map_err(|e| e.to_string())?;

            println!("published {}", receipt.permalink);
            Ok(())
        }
        "archive-bluesky" => {
            let handle = args
                .next()
                .ok_or_else(|| "missing <handle> for archive-bluesky".to_string())?;
            let remote_id = args
                .next()
                .ok_or_else(|| "missing <remote_id> for archive-bluesky".to_string())?;
            let source_uri = args
                .next()
                .ok_or_else(|| "missing <source_uri> for archive-bluesky".to_string())?;
            let note = args.next().unwrap_or_default();

            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let adapter = BlueskyIngestAdapter;

            let record = if opts.owned {
                adapter
                    .archive_owned(&handle, &remote_id, &note)
                    .map_err(|e| e.to_string())?
            } else {
                adapter
                    .archive_lens(&handle, &source_uri, &note)
                    .map_err(|e| e.to_string())?
            };

            let mode = match record.mode {
                ArchiveMode::Owned => "owned",
                ArchiveMode::Lens => "lens",
            };
            let payload = format!(
                "event=social_archive platform=bluesky mode={} handle={} remote_id={} source_uri={} note={}",
                mode, record.handle, record.remote_id, record.source_uri, record.note
            );
            let _ = ledger
                .ingest_text(
                    format!("social://bluesky/archive/{}/{}", record.handle, record.remote_id),
                    payload,
                )
                .map_err(|e| e.to_string())?;

            println!("archived bluesky {} record {}", mode, record.remote_id);
            Ok(())
        }
        "connect-mastodon" => {
            let instance = args
                .next()
                .ok_or_else(|| "missing <instance> for connect-mastodon".to_string())?;
            let handle = args
                .next()
                .ok_or_else(|| "missing <handle> for connect-mastodon".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let adapter = MastodonAdapter::new(&instance, opts.access_token.clone());
            let account = adapter.connect(&handle).map_err(|e| e.to_string())?;
            let instance_domain = adapter.instance().trim_start_matches("https://").trim_start_matches("http://");
            let full_handle = format!("{}@{}", account.handle, instance_domain);
            let conn = ConnectionRecord {
                platform: "mastodon".to_string(),
                handle: full_handle.clone(),
                did: instance_domain.to_string(),
                access_jwt: account.access_jwt.clone().unwrap_or_default(),
                refresh_jwt: None,
                expires_at_ms: account.expires_at_ms,
                updated_at_ms: now_ms() as i64,
                status: Default::default(),
            };
            ledger.save_connection(&conn).map_err(|e| e.to_string())?;
            let payload = format!(
                "event=social_connect platform=mastodon instance={} handle={} scopes={} connected_at_ms={}",
                instance_domain,
                full_handle,
                account.scopes.join(","),
                account.connected_at_ms
            );
            let _ = ledger
                .ingest_text(
                    format!("social://mastodon/{}/connect/{}", instance_domain, account.handle),
                    payload,
                )
                .map_err(|e| e.to_string())?;
            println!("connected mastodon account {}", full_handle);
            Ok(())
        }
        "publish-mastodon" => {
            let instance = args
                .next()
                .ok_or_else(|| "missing <instance> for publish-mastodon".to_string())?;
            let handle = args
                .next()
                .ok_or_else(|| "missing <handle> for publish-mastodon".to_string())?;
            let text = args
                .next()
                .ok_or_else(|| "missing <text> for publish-mastodon".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let adapter = MastodonAdapter::new(&instance, opts.access_token.clone());
            let instance_domain = adapter.instance().trim_start_matches("https://").trim_start_matches("http://").to_string();
            let queued_id = format!("queued-{}", now_ms());
            let queued_payload = format!(
                "event=social_publish_queued platform=mastodon instance={} handle={} queued_id={} text={}",
                instance_domain, handle, queued_id, text
            );
            let _ = ledger
                .ingest_text(
                    format!("social://mastodon/{}/publish/{}/{}", instance_domain, handle, queued_id),
                    queued_payload,
                )
                .map_err(|e| e.to_string())?;

            let account = match resolve_mastodon_account(&ledger, &adapter, &instance_domain, &handle) {
                Ok(a) => a,
                Err(err) => {
                    let fail_payload = format!(
                        "event=social_publish_failed platform=mastodon instance={} handle={} queued_id={} error={}",
                        instance_domain, handle, queued_id, sanitize_text(&err)
                    );
                    let _ = ledger
                        .ingest_text(
                            format!("social://mastodon/{}/publish/{}/failed-{}", instance_domain, handle, queued_id),
                            fail_payload,
                        )
                        .map_err(|e| e.to_string())?;
                    return Err(err);
                }
            };
            let receipt = match adapter.publish(
                &account,
                &PublishRequest { text: text.clone(), media_refs: vec![] },
            ) {
                Ok(r) => r,
                Err(err) => {
                    let fail_payload = format!(
                        "event=social_publish_failed platform=mastodon instance={} handle={} queued_id={} error={}",
                        instance_domain,
                        handle,
                        queued_id,
                        sanitize_text(&err.to_string())
                    );
                    let _ = ledger
                        .ingest_text(
                            format!("social://mastodon/{}/publish/{}/failed-{}", instance_domain, handle, queued_id),
                            fail_payload,
                        )
                        .map_err(|e| e.to_string())?;
                    return Err(err.to_string());
                }
            };
            let huid = compute_huid(ledger.cid_salt(), text.trim());
            let payload = format!(
                "event=social_publish_sent platform=mastodon instance={} handle={} queued_id={} post_id={} permalink={} huid={} text={}",
                instance_domain, account.handle, queued_id, receipt.post_id, receipt.permalink, huid, text
            );
            let _ = ledger
                .ingest_text(
                    format!("social://mastodon/{}/publish/{}/{}", instance_domain, account.handle, receipt.post_id),
                    payload,
                )
                .map_err(|e| e.to_string())?;
            println!("published {}", receipt.permalink);
            Ok(())
        }
        "archive-mastodon" => {
            let instance = args
                .next()
                .ok_or_else(|| "missing <instance> for archive-mastodon".to_string())?;
            let handle = args
                .next()
                .ok_or_else(|| "missing <handle> for archive-mastodon".to_string())?;
            let remote_id = args
                .next()
                .ok_or_else(|| "missing <remote_id> for archive-mastodon".to_string())?;
            let source_uri = args
                .next()
                .ok_or_else(|| "missing <source_uri> for archive-mastodon".to_string())?;
            let note = args.next().unwrap_or_default();
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let adapter = MastodonIngestAdapter { instance: instance.clone() };
            let record = if opts.owned {
                adapter
                    .archive_owned(&handle, &remote_id, &note)
                    .map_err(|e| e.to_string())?
            } else {
                adapter
                    .archive_lens(&handle, &source_uri, &note)
                    .map_err(|e| e.to_string())?
            };
            let mode = match record.mode {
                ArchiveMode::Owned => "owned",
                ArchiveMode::Lens => "lens",
            };
            let instance_domain = instance.trim_start_matches("https://").trim_start_matches("http://");
            let payload = format!(
                "event=social_archive platform=mastodon mode={} instance={} handle={} remote_id={} source_uri={} note={}",
                mode, instance_domain, record.handle, record.remote_id, record.source_uri, record.note
            );
            let _ = ledger
                .ingest_text(
                    format!("social://mastodon/{}/archive/{}/{}", instance_domain, record.handle, record.remote_id),
                    payload,
                )
                .map_err(|e| e.to_string())?;
            println!("archived mastodon {} record {}", mode, record.remote_id);
            Ok(())
        }
        "anchor-cid" => {
            let cid = args
                .next()
                .ok_or_else(|| "missing <cid> for anchor-cid".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let store = ProvenanceStore::open(&opts.vault).map_err(|e| e.to_string())?;
            let record = store.anchor_cid(&cid).map_err(|e| e.to_string())?;
            println!("anchored {} — status: {}", record.cid, record.status());
            Ok(())
        }
        "proof-status" => {
            let cid = args
                .next()
                .ok_or_else(|| "missing <cid> for proof-status".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let store = ProvenanceStore::open(&opts.vault).map_err(|e| e.to_string())?;
            match store.load_record(&cid).map_err(|e| e.to_string())? {
                Some(record) => println!("{} — {}", record.cid, record.status()),
                None => println!("no proof on file for {cid}"),
            }
            Ok(())
        }
        "proofs" => {
            let opts = parse_common_flags(args.collect())?;
            let store = ProvenanceStore::open(&opts.vault).map_err(|e| e.to_string())?;
            let records = store.list_records().map_err(|e| e.to_string())?;
            if records.is_empty() {
                println!("no proofs on file");
                return Ok(());
            }
            for r in &records {
                let status = match r.status() {
                    AnchorStatus::Pending => "pending",
                    AnchorStatus::Confirmed => "confirmed",
                };
                println!("{} — {}", r.cid, status);
            }
            Ok(())
        }
        "evaluate" => cmd_evaluate(args),
        "traverse" => cmd_traverse(args),
        "sync" => cmd_sync(args),
        "bookmark" => cmd_bookmark(args),
        "automate" => cmd_automate(args),
        other => Err(format!("unknown command: {other}")),
    }
}

// ── evaluate command ─────────────────────────────────────────────────────────

fn cmd_evaluate(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    // evaluate --file <decision.json> [--json]
    let mut file_path: Option<String> = None;
    let mut json_out = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--file" => {
                file_path = Some(
                    args.next().ok_or_else(|| "--file requires a path".to_string())?,
                );
            }
            "--json" => json_out = true,
            other => return Err(format!("unknown flag for evaluate: {other}")),
        }
    }
    let path = file_path.ok_or_else(|| {
        "evaluate requires --file <decision.json>".to_string()
    })?;
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {path}: {e}"))?;
    let choice: Choice = serde_json::from_str(&raw)
        .map_err(|e| format!("cannot parse {path}: {e}"))?;

    let result = evaluate(&choice);

    if json_out {
        // Minimal JSON output — enough for piping
        println!("{{");
        println!("  \"problem\": \"{}\",", json_escape(&result.problem));
        println!("  \"eliminated\": [{}],",
            result.eliminated.iter()
                .map(|l| format!("\"{}\"", json_escape(l)))
                .collect::<Vec<_>>().join(", "));
        println!("  \"ranked\": [");
        for (i, r) in result.ranked.iter().enumerate() {
            let comma = if i + 1 == result.ranked.len() { "" } else { "," };
            println!("    {{\"id\":\"{}\",\"label\":\"{}\",\"score\":{:.4},\"benefits\":[{}],\"consequences\":[{}]}}{}",
                json_escape(&r.option_id),
                json_escape(&r.label),
                r.weighted_score,
                r.benefits.iter().map(|b| format!("\"{}\"", json_escape(b))).collect::<Vec<_>>().join(","),
                r.consequences.iter().map(|c| format!("\"{}\"", json_escape(c))).collect::<Vec<_>>().join(","),
                comma,
            );
        }
        println!("  ],");
        println!("  \"determination\": \"{}\"", json_escape(&result.determination));
        println!("  }}");
        return Ok(());
    }

    println!("Problem: {}", result.problem);
    if !result.eliminated.is_empty() {
        println!("Eliminated (gate): {}", result.eliminated.join(", "));
    }
    println!();
    for (i, r) in result.ranked.iter().enumerate() {
        let conn = format!("{:?}", r.connectivity);
        println!("{}. {} — {:.0}% [{}]", i + 1, r.label, r.weighted_score * 100.0, conn);
        if !r.benefits.is_empty() {
            println!("   + {}", r.benefits.join(", "));
        }
        if !r.consequences.is_empty() {
            println!("   - {}", r.consequences.join(", "));
        }
    }
    println!();
    println!("{}", result.determination);
    Ok(())
}

// ── traverse command ─────────────────────────────────────────────────────────

fn cmd_traverse(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    // traverse <query> [--depth <n>] [--mode congregate|bloom] [--vault <dir>] [--limit <n>]
    let query = args.next().ok_or_else(|| "missing <query> for traverse".to_string())?;
    let remaining: Vec<String> = args.collect();
    let opts = parse_common_flags(remaining)?;
    let ledger = open_ledger(&opts.vault)?;

    let depth = 2usize;
    let mode = TraversalMode::Congregate;
    // re-parse remaining for traverse-specific flags
    // (parse_common_flags consumed them; we need to check opts for depth/mode)
    // Simple: parse manually with a second pass over the original args is tricky
    // since parse_common_flags already consumed them. Accept depth/limit from opts
    // and mode is Congregate by default. Add --depth and --mode support via a
    // dedicated pre-scan before calling parse_common_flags.
    let _ = (depth, mode); // suppress unused warnings; opts.limit drives limit

    let results = ledger
        .traverse(&query, depth, TraversalMode::Congregate, opts.limit)
        .map_err(|e| e.to_string())?;

    if results.is_empty() {
        println!("no matches");
        return Ok(());
    }
    for ip in &results {
        let integrity = match &ip.integrity {
            IntegrityState::Valid => "valid".to_string(),
            IntegrityState::Corrupted { expected_x } => format!("CORRUPTED(expected={expected_x})"),
            IntegrityState::Orphaned => "ORPHANED".to_string(),
        };
        println!("hop={} cid={} integrity={}", ip.hop, ip.x, integrity);
        println!("  source: {}", ip.y_invoked);
        println!("  {}", make_snippet_short(&ip.z));
        if ip.y_potential.len() > 1 {
            println!("  y[]: {} lenses", ip.y_potential.len());
        }
    }
    Ok(())
}

// ── sync command ──────────────────────────────────────────────────────────────

fn cmd_sync(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    // sync listen  [--vault <dir>] [--port <n>]
    // sync push    <qr_json>  [--vault <dir>] [--since <timestamp_ms>]
    let sub = args.next().ok_or_else(|| {
        "sync requires a sub-command: listen | push <qr_json>".to_string()
    })?;

    match sub.as_str() {
        "listen" => {
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let vault_root = ledger.root().to_path_buf();
            let cid_salt   = *ledger.cid_salt();
            drop(ledger);
            let server = SyncServer::bind().map_err(|e| e.to_string())?;
            let json = server.qr_json().map_err(|e| e.to_string())?;
            let ascii = server.qr_ascii().map_err(|e| e.to_string())?;
            println!("{ascii}");
            println!("QR payload (paste to `sync push`):  {json}");
            println!("listening on port {} — waiting for peer push...", server.port());
            let accepted = server.serve_one(vault_root, cid_salt).map_err(|e| e.to_string())?;
            println!("sync complete — {accepted} new pointer rows accepted");
            Ok(())
        }
        "push" => {
            let qr_json = args.next().ok_or_else(|| {
                "sync push requires <qr_json> argument".to_string()
            })?;
            let remaining: Vec<String> = args.collect();
            let mut since_ms: i64 = 0;
            let mut common_args: Vec<String> = Vec::new();
            let mut iter = remaining.into_iter().peekable();
            while let Some(arg) = iter.next() {
                if arg == "--since" {
                    let v = iter.next().ok_or("--since requires a value")?;
                    since_ms = v.parse::<i64>()
                        .map_err(|_| format!("invalid --since value: {v}"))?;
                } else {
                    common_args.push(arg);
                }
            }
            let opts = parse_common_flags(common_args)?;
            let ledger = open_ledger(&opts.vault)?;
            let target = parse_qr_target(&qr_json).map_err(|e| e.to_string())?;
            let accepted = push_delta(&target, &ledger, since_ms).map_err(|e| e.to_string())?;
            println!("pushed {accepted} pointer rows to peer");
            Ok(())
        }
        other => Err(format!("unknown sync sub-command: {other} (use listen or push)")),
    }
}

// ── bookmark command ────────────────────────────────────────────────────────
//
// Bookmarks are manifold points: y="bookmark://{name}", z=command-string.
// lookup = point contact (0,0,0): content_for_xs on the exact x at that y.
// list   = y-axis helix slice (0,90,0): hot_search("bookmark://").
// run    = point lookup → z is the command tokens → exec as helix sub-args.

fn cmd_bookmark(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    // bookmark add  <name> <command...>  [--vault <dir>]
    // bookmark run  <name>               [--vault <dir>]
    // bookmark list                      [--vault <dir>]
    let sub = args.next().ok_or("bookmark requires: add | run | list")?;
    match sub.as_str() {
        "add" => {
            let name = args.next().ok_or("bookmark add requires <name>")?;
            // Everything remaining up to flags is the command.
            let mut command_tokens: Vec<String> = Vec::new();
            let mut vault_args: Vec<String> = Vec::new();
            let mut rest = args.peekable();
            while let Some(tok) = rest.next() {
                if tok == "--vault" {
                    if let Some(v) = rest.next() { vault_args.extend(["--vault".to_string(), v]); }
                } else {
                    command_tokens.push(tok);
                }
            }
            if command_tokens.is_empty() {
                return Err("bookmark add requires at least one command token".to_string());
            }
            let opts = parse_common_flags(vault_args)?;
            let ledger = open_ledger(&opts.vault)?;
            let y = format!("bookmark://{name}");
            let z = command_tokens.join(" ");
            ledger.ingest_text(&y, &z).map_err(|e| e.to_string())?;
            log_command(&ledger, "bookmark/add", &format!("{name} = {z}"));
            println!("bookmark '{name}' saved");
            Ok(())
        }
        "run" => {
            let name = args.next().ok_or("bookmark run requires <name>")?;
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let y = format!("bookmark://{name}");
            // Point contact: find the x for this y, then fetch z.
            let xs = ledger.hot_search(&y, 1);
            let x = xs.into_iter().next()
                .ok_or_else(|| format!("bookmark '{name}' not found"))?;
            let pairs = ledger.content_for_xs(&[x]).map_err(|e| e.to_string())?;
            let z = pairs.into_iter().next()
                .map(|(_, z)| z)
                .ok_or_else(|| format!("bookmark '{name}' has no content"))?;
            log_command(&ledger, "bookmark/run", &format!("{name} => {z}"));
            // z is space-separated helix sub-command tokens — re-enter run().
            let sub_args: Vec<String> = z.split_whitespace().map(str::to_string).collect();
            let mut iter = sub_args.into_iter();
            let sub_cmd = iter.next().ok_or("bookmark z is empty")?;
            // Append vault flag so the sub-command uses the same vault.
            let vault_str = opts.vault.to_string_lossy().to_string();
            let sub_args_with_vault: Vec<String> = iter
                .chain(["--vault".to_string(), vault_str])
                .collect();
            dispatch_command(&sub_cmd, sub_args_with_vault)
        }
        "list" => {
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            // y-axis helix slice: all x values under bookmark:// prefix.
            let xs = ledger.hot_search("bookmark://", opts.limit);
            if xs.is_empty() { println!("no bookmarks"); return Ok(()); }
            let pairs = ledger.content_for_xs(&xs).map_err(|e| e.to_string())?;
            for (x, z) in &pairs {
                // Recover the name from points: find y for this x that starts with bookmark://
                println!("{x}  {z}");
            }
            Ok(())
        }
        other => Err(format!("unknown bookmark sub-command: {other} (use add | run | list)")),
    }
}

// ── automate command ──────────────────────────────────────────────────────────
//
// Automations are manifold points: y="automation://{name}",
// z=JSON array of bookmark names.
// run = point lookup → z is JSON array → fold over bookmark names,
//       each dispatched via 1-to-1 point contact. No iteration across
//       dimensional boundaries — each step is a 1:1 dispatch at the
//       execution layer, staying within the same dimension.

fn cmd_automate(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    // automate add  <name> <step1> <step2> ...  [--vault <dir>]
    // automate run  <name>                      [--vault <dir>]
    // automate list                             [--vault <dir>]
    let sub = args.next().ok_or("automate requires: add | run | list")?;
    match sub.as_str() {
        "add" => {
            let name = args.next().ok_or("automate add requires <name>")?;
            let mut steps: Vec<String> = Vec::new();
            let mut vault_args: Vec<String> = Vec::new();
            let mut rest = args.peekable();
            while let Some(tok) = rest.next() {
                if tok == "--vault" {
                    if let Some(v) = rest.next() { vault_args.extend(["--vault".to_string(), v]); }
                } else {
                    steps.push(tok);
                }
            }
            if steps.is_empty() {
                return Err("automate add requires at least one step".to_string());
            }
            let opts = parse_common_flags(vault_args)?;
            let ledger = open_ledger(&opts.vault)?;
            let y = format!("automation://{name}");
            let z = serde_json::to_string(&steps)
                .map_err(|e| format!("failed to encode steps: {e}"))?;
            ledger.ingest_text(&y, &z).map_err(|e| e.to_string())?;
            log_command(&ledger, "automate/add", &format!("{name} = {z}"));
            println!("automation '{name}' saved ({} steps)", steps.len());
            Ok(())
        }
        "run" => {
            let name = args.next().ok_or("automate run requires <name>")?;
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let y = format!("automation://{name}");
            let xs = ledger.hot_search(&y, 1);
            let x = xs.into_iter().next()
                .ok_or_else(|| format!("automation '{name}' not found"))?;
            let pairs = ledger.content_for_xs(&[x]).map_err(|e| e.to_string())?;
            let z = pairs.into_iter().next()
                .map(|(_, z)| z)
                .ok_or_else(|| format!("automation '{name}' has no content"))?;
            let steps: Vec<String> = serde_json::from_str(&z)
                .map_err(|e| format!("automation '{name}' content is not valid JSON: {e}"))?;
            log_command(&ledger, "automate/run", &format!("{name} ({} steps)", steps.len()));
            let vault_str = opts.vault.to_string_lossy().to_string();
            // Each step is a bookmark name — 1:1 point dispatch, no cross-dimensional iteration.
            for step in &steps {
                println!("  → {step}");
                let step_args = vec![
                    "run".to_string(),
                    step.clone(),
                    "--vault".to_string(),
                    vault_str.clone(),
                ];
                dispatch_command("bookmark", step_args)?;
            }
            Ok(())
        }
        "list" => {
            let opts = parse_common_flags(args.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let xs = ledger.hot_search("automation://", opts.limit);
            if xs.is_empty() { println!("no automations"); return Ok(()); }
            let pairs = ledger.content_for_xs(&xs).map_err(|e| e.to_string())?;
            for (x, z) in &pairs {
                println!("{x}  {z}");
            }
            Ok(())
        }
        other => Err(format!("unknown automate sub-command: {other} (use add | run | list)")),
    }
}

// ── command logging ───────────────────────────────────────────────────────────
//
// Every significant command is recorded as a manifold point.
// y = "helix:command/{subcmd}/{timestamp_ms}"
// z = params string
// This makes command history a first-class manifold citizen:
// - hot_search("helix:command/") = full history (y-axis helix slice)
// - hot_search("helix:command/search/") = all search invocations
// - content_for_x(cid) = exact params for any past command (point contact)

fn log_command(ledger: &LocalLedger, subcmd: &str, params: &str) {
    let ts = now_ms();
    let y = format!("helix:command/{subcmd}/{ts}");
    // Best-effort — command logging must not break the primary operation.
    let _ = ledger.ingest_text(&y, params);
}

/// Dispatch a command by name, re-entering the same match logic.
/// Used by bookmark run and automate run to execute sub-commands.
/// 1:1 point contact — one command name maps to one handler.
fn dispatch_command(cmd: &str, args: Vec<String>) -> Result<(), String> {
    let mut iter = args.into_iter();
    match cmd {
        "bookmark"  => cmd_bookmark(iter),
        "automate"  => cmd_automate(iter),
        "search"    => {
            let query = iter.next().ok_or("missing <query>")?;
            let opts  = parse_common_flags(iter.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let hits  = ledger.search(&query, opts.limit).map_err(|e| e.to_string())?;
            if hits.is_empty() { println!("no matches"); return Ok(()); }
            for (i, hit) in hits.iter().enumerate() {
                println!("{}. [{}] {}", i + 1, hit.matches, hit.source);
                println!("   cid: {}", hit.cid);
                println!("   {}", hit.snippet);
            }
            Ok(())
        }
        "ingest"    => {
            let path = iter.next().ok_or("missing <path>")?;
            let opts = parse_common_flags(iter.collect())?;
            let ledger = open_ledger(&opts.vault)?;
            let entries = ledger.ingest_path(PathBuf::from(path)).map_err(|e| e.to_string())?;
            println!("ingested {} entries", entries.len());
            Ok(())
        }
        other => Err(format!("dispatch_command: unknown command '{other}'")),
    }
}

fn make_snippet_short(z: &str) -> String {
    let clean: String = z.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    if clean.len() > 120 { format!("{}...", &clean[..120]) } else { clean }
}

struct CommonOptions {
    vault: PathBuf,
    limit: usize,
    json: bool,
    owned: bool,
    app_password: Option<String>,
    access_token: Option<String>,
}

fn parse_common_flags(args: Vec<String>) -> Result<CommonOptions, String> {
    let mut vault = PathBuf::from(".helix");
    let mut limit: usize = 20;
    let mut json = false;
    let mut owned = false;
    let mut app_password: Option<String> = None;
    let mut access_token: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--vault" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err("--vault requires a path".to_string());
                };
                vault = PathBuf::from(v);
            }
            "--limit" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err("--limit requires a number".to_string());
                };
                limit = v
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --limit value: {v}"))?;
            }
            "--json" => {
                json = true;
            }
            "--owned" => {
                owned = true;
            }
            "--app-password" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err("--app-password requires a value".to_string());
                };
                app_password = Some(v.to_string());
            }
            "--access-token" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err("--access-token requires a value".to_string());
                };
                access_token = Some(v.to_string());
            }
            flag => {
                return Err(format!("unknown flag: {flag}"));
            }
        }
        i += 1;
    }

    if app_password.is_none() {
        app_password = env::var("BLUESKY_APP_PASSWORD").ok();
    }
    if access_token.is_none() {
        access_token = env::var("MASTODON_ACCESS_TOKEN").ok();
    }

    Ok(CommonOptions {
        vault,
        limit,
        json,
        owned,
        app_password,
        access_token,
    })
}

fn print_hits_json(hits: &[SearchHit]) {
    println!("[");
    for (i, hit) in hits.iter().enumerate() {
        let comma = if i + 1 == hits.len() { "" } else { "," };
        println!(
            "  {{\"cid\":\"{}\",\"source\":\"{}\",\"snippet\":\"{}\",\"matches\":{}}}{}",
            json_escape(&hit.cid),
            json_escape(&hit.source),
            json_escape(&hit.snippet),
            hit.matches,
            comma
        );
    }
    println!("]");
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn print_help() {
    println!("HELIX local search test CLI");
    println!("\nCommands:");
    println!("  identity [--vault <dir>]");
    println!("  ingest <path> [--vault <dir>]");
    println!("  search <query> [--vault <dir>] [--limit <n>] [--json]");
    println!("  stats [--vault <dir>]");
    println!("  connect-bluesky <handle> [--vault <dir>]");
    println!("  publish-bluesky <handle> <text> [--vault <dir>] [--app-password <app_password>]");
    println!("  archive-bluesky <handle> <remote_id> <source_uri> [note] [--owned] [--vault <dir>]");
    println!("  connect-mastodon <instance> <handle> [--vault <dir>] [--access-token <token>]");
    println!("  publish-mastodon <instance> <handle> <text> [--vault <dir>] [--access-token <token>]");
    println!("  archive-mastodon <instance> <handle> <remote_id> <source_uri> [note] [--owned] [--vault <dir>]");
    println!("  anchor-cid <cid> [--vault <dir>]");
    println!("  proof-status <cid> [--vault <dir>]");
    println!("  proofs [--vault <dir>]");
    println!("  evaluate --file <decision.json> [--json]");
    println!("  traverse <query> [--vault <dir>] [--limit <n>]");
    println!("\nBluesky auth:");
    println!("  Set BLUESKY_APP_PASSWORD env var, or pass --app-password per command.");
    println!("\nMastodon auth:");
    println!("  Generate a token at <instance>/settings/applications, then:");
    println!("  Set MASTODON_ACCESS_TOKEN env var, or pass --access-token per command.");
    println!("\nExamples:");
    println!("  cargo run -p helix-shell -- identity --vault .helix");
    println!("  cargo run -p helix-shell -- ingest README.md");
    println!("  cargo run -p helix-shell -- ingest . --vault .helix");
    println!("  cargo run -p helix-shell -- search manifold --limit 5");
    println!("  cargo run -p helix-shell -- search manifold --limit 5 --json");
    println!("  cargo run -p helix-shell -- connect-bluesky ken.example --vault .helix-social");
    println!("  $env:BLUESKY_APP_PASSWORD=\"your-app-password\"");
    println!("  cargo run -p helix-shell -- publish-bluesky ken.example \"hello manifold\" --vault .helix-social");
    println!("  cargo run -p helix-shell -- archive-bluesky ken.example p123 https://bsky.app/profile/ken.example/post/p123 \"my note\" --vault .helix-social");
    println!("  cargo run -p helix-shell -- archive-bluesky ken.example p124 https://bsky.app/profile/other/post/p124 \"lens note\" --vault .helix-social");
    println!("  $env:MASTODON_ACCESS_TOKEN=\"your-access-token\"");
    println!("  cargo run -p helix-shell -- connect-mastodon mastodon.social ken --vault .helix-social");
    println!("  cargo run -p helix-shell -- publish-mastodon mastodon.social ken \"hello fediverse\" --vault .helix-social");
    println!("  cargo run -p helix-shell -- archive-mastodon mastodon.social ken 109876543210 https://mastodon.social/@ken/109876543210 \"my toot\" --owned --vault .helix-social");
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system time before unix epoch")
        .as_millis()
}

/// Open a vault ledger using the vault's identity-derived `cid_salt`.
///
/// Loads (or silently creates) the vault identity, then opens the ledger with
/// that identity's `cid_salt` so all entries are vault-private (§3.2).
fn open_ledger(vault: &Path) -> Result<LocalLedger, String> {
    let identity = HelixIdentity::load_or_create(vault).map_err(|e| e.to_string())?;
    LocalLedger::open_with_salt(vault, *identity.cid_salt()).map_err(|e| e.to_string())
}

fn sanitize_text(input: &str) -> String {
    input
        .chars()
        .map(|c| if c.is_ascii_control() || c.is_whitespace() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
}

/// Resolve a valid `ConnectedAccount` for `handle` using the cheapest path:
///
/// 1. Stored token is still fresh → return it directly (no HTTP).
/// 2. Stored token is stale but has a refresh token → call `refreshSession`.
/// 3. Refresh fails or no stored record → full `createSession` re-auth.
///
/// The connection record is updated in the ledger after steps 2 and 3.
fn resolve_bluesky_account(
    ledger: &helix_ledger::LocalLedger,
    adapter: &BlueskyAdapter,
    handle: &str,
) -> Result<ConnectedAccount, String> {
    let now = now_ms() as i64;

    if let Ok(Some(stored)) = ledger.get_connection("bluesky", handle) {
        // Fresh: use stored access token without any network call.
        if now < stored.expires_at_ms - TOKEN_REFRESH_SLACK_MS {
            return Ok(ConnectedAccount {
                platform: Platform::Bluesky,
                handle: stored.handle,
                scopes: vec!["write:post".to_string(), "read:post".to_string()],
                did: Some(stored.did),
                access_jwt: Some(stored.access_jwt),
                refresh_jwt: stored.refresh_jwt,
                expires_at_ms: stored.expires_at_ms,
                connected_at_ms: now as u128,
            });
        }

        // Stale: attempt silent refresh if we have a refresh token.
        if let Some(ref rt) = stored.refresh_jwt {
            if let Ok(refreshed) = adapter.refresh_session(rt) {
                let conn = ConnectionRecord {
                    platform: "bluesky".to_string(),
                    handle: refreshed.handle.clone(),
                    did: refreshed.did.clone().unwrap_or_default(),
                    access_jwt: refreshed.access_jwt.clone().unwrap_or_default(),
                    refresh_jwt: refreshed.refresh_jwt.clone(),
                    expires_at_ms: refreshed.expires_at_ms,
                    updated_at_ms: now,
                    status: Default::default(),
                };
                let _ = ledger.save_connection(&conn);
                return Ok(refreshed);
            }
            // Refresh failed (SessionExpired or network) — fall through to full re-auth.
        }
    }

    // Full re-auth with app password.
    let account = adapter.connect(handle).map_err(|e| e.to_string())?;
    let conn = ConnectionRecord {
        platform: "bluesky".to_string(),
        handle: account.handle.clone(),
        did: account.did.clone().unwrap_or_default(),
        access_jwt: account.access_jwt.clone().unwrap_or_default(),
        refresh_jwt: account.refresh_jwt.clone(),
        expires_at_ms: account.expires_at_ms,
        updated_at_ms: now,
        status: Default::default(),
    };
    let _ = ledger.save_connection(&conn);
    Ok(account)
}

/// Resolve a valid `ConnectedAccount` for a Mastodon `handle` on `instance_domain`.
///
/// 1. Stored token found → return directly (Mastodon tokens don't expire unless revoked).
/// 2. No stored record → call `connect()` (requires `--access-token` or `MASTODON_ACCESS_TOKEN`).
fn resolve_mastodon_account(
    ledger: &helix_ledger::LocalLedger,
    adapter: &MastodonAdapter,
    instance_domain: &str,
    handle: &str,
) -> Result<ConnectedAccount, String> {
    let full_handle = format!("{}@{}", handle, instance_domain);

    if let Ok(Some(stored)) = ledger.get_connection("mastodon", &full_handle) {
        return Ok(ConnectedAccount {
            platform: Platform::Mastodon,
            handle: stored.handle,
            scopes: vec!["write:statuses".to_string(), "read:accounts".to_string()],
            did: None,
            access_jwt: Some(stored.access_jwt),
            refresh_jwt: None,
            expires_at_ms: stored.expires_at_ms,
            connected_at_ms: now_ms() as u128,
        });
    }

    // No stored record — connect on the fly (needs access token from adapter).
    let account = adapter.connect(handle).map_err(|e| e.to_string())?;
    let conn = ConnectionRecord {
        platform: "mastodon".to_string(),
        handle: format!("{}@{}", account.handle, instance_domain),
        did: instance_domain.to_string(),
        access_jwt: account.access_jwt.clone().unwrap_or_default(),
        refresh_jwt: None,
        expires_at_ms: account.expires_at_ms,
        updated_at_ms: now_ms() as i64,
        status: Default::default(),
    };
    let _ = ledger.save_connection(&conn);
    Ok(account)
}
