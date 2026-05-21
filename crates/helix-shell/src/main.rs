//! Local HELIX CLI for on-machine ingest/search testing.
//!
//! This binary is intentionally small and stable while the full desktop shell
//! and runtime integrations are phased in.

use std::env;
use std::path::PathBuf;

use helix_ledger::{LocalLedger, SearchHit};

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
        other => Err(format!("unknown command: {other}")),
    }
}

struct CommonOptions {
    vault: PathBuf,
    limit: usize,
    json: bool,
}

fn parse_common_flags(args: Vec<String>) -> Result<CommonOptions, String> {
    let mut vault = PathBuf::from(".helix");
    let mut limit: usize = 20;
    let mut json = false;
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
            flag => {
                return Err(format!("unknown flag: {flag}"));
            }
        }
        i += 1;
    }
    Ok(CommonOptions { vault, limit, json })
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
    println!("\nExamples:");
    println!("  cargo run -p helix-shell -- ingest README.md");
    println!("  cargo run -p helix-shell -- ingest . --vault .helix");
    println!("  cargo run -p helix-shell -- search manifold --limit 5");
    println!("  cargo run -p helix-shell -- search manifold --limit 5 --json");
}
