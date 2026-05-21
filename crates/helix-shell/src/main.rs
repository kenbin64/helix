//! Local HELIX CLI for on-machine ingest/search testing.
//!
//! This binary is intentionally small and stable while the full desktop shell
//! and runtime integrations are phased in.

use std::env;
use std::path::PathBuf;

use helix_ingest::{ArchiveMode, BlueskyIngestAdapter, SocialIngestAdapter};
use helix_ledger::{LocalLedger, SearchHit};
use helix_publish::{BlueskyAdapter, PublishRequest, PublisherAdapter};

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
        "ingest" => {
            let path = args.next().ok_or_else(|| "missing <path> for ingest".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let vault = opts.vault;
            let ledger = LocalLedger::open(vault).map_err(|e| e.to_string())?;
            let entries = ledger.ingest_path(PathBuf::from(path)).map_err(|e| e.to_string())?;
            println!("ingested {} entries into {}", entries.len(), ledger.root().display());
            Ok(())
        }
        "search" => {
            let query = args.next().ok_or_else(|| "missing <query> for search".to_string())?;
            let opts = parse_common_flags(args.collect())?;
            let vault = opts.vault;
            let limit = opts.limit;
            let ledger = LocalLedger::open(vault).map_err(|e| e.to_string())?;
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
            let ledger = LocalLedger::open(vault).map_err(|e| e.to_string())?;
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
            let ledger = LocalLedger::open(opts.vault).map_err(|e| e.to_string())?;
            let adapter = BlueskyAdapter;
            let account = adapter.connect(&handle).map_err(|e| e.to_string())?;
            let payload = format!(
                "event=social_connect platform=bluesky handle={} scopes={} connected_at_ms={}",
                account.handle,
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
            let ledger = LocalLedger::open(opts.vault).map_err(|e| e.to_string())?;
            let adapter = BlueskyAdapter;
            let account = adapter.connect(&handle).map_err(|e| e.to_string())?;
            let receipt = adapter
                .publish(
                    &account,
                    &PublishRequest {
                        text: text.clone(),
                        media_refs: vec![],
                    },
                )
                .map_err(|e| e.to_string())?;

            let payload = format!(
                "event=social_publish platform=bluesky handle={} post_id={} permalink={} text={}",
                account.handle, receipt.post_id, receipt.permalink, text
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
            let ledger = LocalLedger::open(opts.vault).map_err(|e| e.to_string())?;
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
        other => Err(format!("unknown command: {other}")),
    }
}

struct CommonOptions {
    vault: PathBuf,
    limit: usize,
    json: bool,
    owned: bool,
}

fn parse_common_flags(args: Vec<String>) -> Result<CommonOptions, String> {
    let mut vault = PathBuf::from(".helix");
    let mut limit: usize = 20;
    let mut json = false;
    let mut owned = false;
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
            flag => {
                return Err(format!("unknown flag: {flag}"));
            }
        }
        i += 1;
    }
    Ok(CommonOptions {
        vault,
        limit,
        json,
        owned,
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
    println!("  ingest <path> [--vault <dir>]");
    println!("  search <query> [--vault <dir>] [--limit <n>] [--json]");
    println!("  stats [--vault <dir>]");
    println!("  connect-bluesky <handle> [--vault <dir>]");
    println!("  publish-bluesky <handle> <text> [--vault <dir>]");
    println!("  archive-bluesky <handle> <remote_id> <source_uri> [note] [--owned] [--vault <dir>]");
    println!("\nExamples:");
    println!("  cargo run -p helix-shell -- ingest README.md");
    println!("  cargo run -p helix-shell -- ingest . --vault .helix");
    println!("  cargo run -p helix-shell -- search manifold --limit 5");
    println!("  cargo run -p helix-shell -- search manifold --limit 5 --json");
    println!("  cargo run -p helix-shell -- connect-bluesky ken.example --vault .helix-social");
    println!("  cargo run -p helix-shell -- publish-bluesky ken.example \"hello manifold\" --vault .helix-social");
    println!("  cargo run -p helix-shell -- archive-bluesky ken.example p123 https://bsky.app/profile/ken.example/post/p123 \"my note\" --vault .helix-social");
    println!("  cargo run -p helix-shell -- archive-bluesky ken.example p124 https://bsky.app/profile/other/post/p124 \"lens note\" --vault .helix-social");
}
