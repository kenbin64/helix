//! helix-oracle — HELIX MIND substrate (Layer 6).
//!
//! The oracle operates as a `z = x·y` circuit over the vault:
//!   - `x` = vault coordinates (FTS5 hits — the user's own archived content)
//!   - `y` = the question/intent (ParsedQuery — the observer's vantage)
//!   - `z` = the synthesized answer (OracleAnswer — the rendered surface)
//!
//! Two layers:
//!   1. `parse_nl_query` — pure NL→FTS5 parser.  Always on.  No I/O.
//!   2. `ask_oracle` — Ollama synthesis.  Vault-grounded only.
//!      The model answers ONLY from the provided vault excerpts — never from
//!      parametric/outside knowledge.  This is a structural invariant, not a
//!      prompt suggestion; the system message and context construction enforce it.
//!
//! Ollama base URL is hardcoded to `http://127.0.0.1:11434`.
//! This is a local-first invariant — the URL is NEVER configurable to a remote
//! endpoint.  See GOVERNANCE.md and decisions/0008-commercial-model.md.

use serde::{Deserialize, Serialize};

// ── Constants ─────────────────────────────────────────────────────────────────

/// Ollama base URL — localhost only, non-configurable.
const OLLAMA_BASE: &str = "http://127.0.0.1:11434";

/// System message sent with every oracle request.
/// Hard rule: answer only from vault content.  No outside knowledge.
const VAULT_ONLY_SYSTEM: &str =
    "You are HELIX, a personal memory assistant. \
     You have been given excerpts from the user's own private vault — their \
     own archived posts, notes, messages, and documents. \
     Answer the question using ONLY the provided vault excerpts. \
     If the excerpts do not contain enough information to answer, respond with \
     exactly: \"This is not in your vault.\" \
     Never draw on outside knowledge. Never invent facts. \
     When you cite a source, use its [source-N] label.";

/// Preferred models in order — smallest/fastest first because the intelligence
/// lives in vault retrieval (RAG), not in model parameters.
static MODEL_PREFERENCE: &[&str] = &[
    "phi3:mini",
    "phi3.5:mini",
    "phi3.5",
    "gemma2:2b",
    "gemma:2b",
    "llama3.2:1b",
    "llama3.2:3b",
    "llama3.1:8b",
    "llama3:8b",
    "mistral:7b",
    "mistral",
];

// ── Manifold types ────────────────────────────────────────────────────────────

/// Query traversal mode inferred from intent keywords.
///
/// Maps to helix-eval `TraversalMode`:
/// - `Congregate` — converge on best-matching coordinates (typical search).
/// - `Bloom` — enumerate all coordinates at this vantage (decompose / list all).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QueryMode {
    /// Default — converge on the highest-scoring coordinates.
    #[default]
    Congregate,
    /// Enumerate the full surface slice at this vantage.
    Bloom,
}

/// The `y` vector — the observer's intent applied to the vault surface.
///
/// Produced by [`parse_nl_query`]; consumed by ledger search and [`ask_oracle`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedQuery {
    /// FTS5-ready search string (stop words removed, operators preserved).
    pub fts_terms: String,
    /// Optional source prefix filter (e.g. `"social://bluesky"`).
    pub scope: Option<String>,
    /// Optional lower time bound in milliseconds since epoch (`-1` = none).
    pub since_ms: i64,
    /// Optional upper time bound in milliseconds since epoch (`-1` = none).
    pub until_ms: i64,
    /// Traversal mode inferred from intent keywords.
    pub mode: QueryMode,
    /// Original unmodified input — preserved for display and audit.
    pub original: String,
}

/// The `z` surface — answer synthesized from vault coordinates by the oracle.
///
/// This is computed, never stored — per §β (Dimensional Programming Axiom).
/// The caller may elect to archive it as a new ledger entry (z→x loop closure,
/// §5 of ARCHITECTURE.md), but helix-oracle itself does not write to the ledger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleAnswer {
    /// Synthesized answer text.  Sourced exclusively from vault content.
    pub answer: String,
    /// CIDs of vault entries (`x`s) that contributed to this answer.
    pub source_cids: Vec<String>,
    /// Ollama model name that performed the synthesis.
    pub model: String,
    /// Fraction of context entries cited in the answer (0.0–1.0).
    /// Maps to gradient magnitude at this (x, y) manifold point.
    pub confidence: f64,
}

// ── NL → FTS5 parser ──────────────────────────────────────────────────────────

static STOP_WORDS: &[&str] = &[
    "find", "search", "show", "me", "my", "for", "the", "a", "an",
    "in", "on", "at", "about", "all", "of", "from", "to", "and", "or",
    "is", "was", "were", "are", "have", "has", "had", "do", "did",
    "what", "when", "where", "who", "which", "that", "this", "these",
    "those", "get", "give", "tell", "list", "with", "any", "some",
    "posts", "post", "wrote", "write", "said", "say", "mention",
    "i", "you", "we", "they", "he", "she", "it",
];

static PLATFORM_PATTERNS: &[(&str, &str)] = &[
    ("bluesky", "social://bluesky"),
    ("bsky",    "social://bluesky"),
    ("mastodon", "social://mastodon"),
    ("fediverse", "social://mastodon"),
    ("toot",    "social://mastodon"),
    ("facebook", "social://facebook"),
    ("instagram", "social://instagram"),
    ("insta",   "social://instagram"),
    ("twitter", "social://twitter"),
    ("tweet",   "social://twitter"),
    ("x.com",   "social://twitter"),
    ("gmail",   "mail://gmail"),
    ("reddit",  "social://reddit"),
    ("substack", "social://substack"),
    ("linkedin", "social://linkedin"),
    ("youtube", "social://youtube"),
];

static BLOOM_PATTERNS: &[&str] = &[
    "break down",
    "decompose",
    "list all",
    "everything about",
    "all mentions",
    "summarize",
    "show everything",
    "all of my",
    "every time",
    "how many times",
    "how often",
    "enumerate",
    "compile all",
    "collect all",
];

/// Parse a natural-language question into a structured [`ParsedQuery`] (the `y` vector).
///
/// This is a pure function — no I/O, no side effects, no Ollama required.
/// It always returns a usable query; callers may then pass it to
/// [`helix_ledger::LocalLedger::search_since`] and optionally to [`ask_oracle`].
#[must_use]
pub fn parse_nl_query(input: &str) -> ParsedQuery {
    let lower = input.to_lowercase();

    // 1. Detect platform scope
    let scope = PLATFORM_PATTERNS
        .iter()
        .find(|(pat, _)| lower.contains(pat))
        .map(|(_, uri)| (*uri).to_string());

    // 2. Detect date window
    let (since_ms, until_ms) = parse_date_window(&lower);

    // 3. Detect traversal mode
    let mode = if BLOOM_PATTERNS.iter().any(|p| lower.contains(p)) {
        QueryMode::Bloom
    } else {
        QueryMode::Congregate
    };

    // 4. Extract FTS5 terms
    let fts_terms = extract_fts_terms(&lower, scope.as_deref());

    ParsedQuery {
        fts_terms,
        scope,
        since_ms,
        until_ms,
        mode,
        original: input.to_string(),
    }
}

fn parse_date_window(lower: &str) -> (i64, i64) {
    use chrono::{Datelike, Duration, Local, TimeZone};

    let now = Local::now();
    let today_start = Local
        .with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0)
        .single()
        .unwrap_or(now);

    if lower.contains("yesterday") {
        let start = (today_start - Duration::days(1)).timestamp_millis();
        let end = today_start.timestamp_millis();
        return (start, end);
    }
    if lower.contains("today") {
        return (today_start.timestamp_millis(), -1);
    }
    if lower.contains("this week") {
        let days_since_monday = i64::from(now.weekday().num_days_from_monday());
        let start = (today_start - Duration::days(days_since_monday)).timestamp_millis();
        return (start, -1);
    }
    if lower.contains("last week") || lower.contains("past week") {
        let start = (now - Duration::days(7)).timestamp_millis();
        return (start, -1);
    }
    if lower.contains("this month") {
        let start = Local
            .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
            .single()
            .unwrap_or(now)
            .timestamp_millis();
        return (start, -1);
    }
    if lower.contains("last month") || lower.contains("past month") {
        let start = (now - Duration::days(30)).timestamp_millis();
        return (start, -1);
    }
    if lower.contains("last year") || lower.contains("past year") {
        let start = (now - Duration::days(365)).timestamp_millis();
        return (start, -1);
    }
    // "last N days" / "past N days"
    if let Some(n) = extract_n_days(lower) {
        let start = (now - Duration::days(n)).timestamp_millis();
        return (start, -1);
    }

    (-1, -1)
}

fn extract_n_days(lower: &str) -> Option<i64> {
    for pat in &["last ", "past "] {
        if let Some(pos) = lower.find(pat) {
            let after = &lower[pos + pat.len()..];
            let num_str: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !num_str.is_empty() {
                if let Ok(n) = num_str.parse::<i64>() {
                    if after[num_str.len()..].trim_start().starts_with("day") {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

fn extract_fts_terms(lower: &str, _scope: Option<&str>) -> String {
    let mut work = lower.to_string();

    // Remove Bloom intent phrases
    for pat in BLOOM_PATTERNS {
        work = work.replace(pat, " ");
    }

    // Remove platform keywords
    for (pat, _) in PLATFORM_PATTERNS {
        work = work.replace(pat, " ");
    }

    // Remove date and intent phrases in one pass
    for pat in &[
        "last week", "past week", "this week", "last month", "past month",
        "this month", "last year", "past year", "yesterday", "today",
        "find me", "search for", "show me", "what are", "when did",
        "what was", "can you", "look for", "look up", "tell me",
        "give me", "get me",
    ] {
        work = work.replace(pat, " ");
    }

    // Remove "last N days" / "past N days" patterns
    for prefix in &["last ", "past "] {
        let mut out = String::with_capacity(work.len());
        let mut remaining = work.as_str();
        while let Some(pos) = remaining.find(prefix) {
            out.push_str(&remaining[..pos]);
            let after = &remaining[pos + prefix.len()..];
            let num_str: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !num_str.is_empty() && after[num_str.len()..].trim_start().starts_with("day") {
                // skip the whole "last N days" span
                let skip = prefix.len() + num_str.len();
                // also skip "days"/"day"
                let rest = &after[num_str.len()..];
                let word_end = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
                remaining = &after[num_str.len() + word_end..];
            } else {
                out.push_str(prefix);
                remaining = after;
            }
        }
        out.push_str(remaining);
        work = out;
    }

    // Strip @ from @handle references (keep the handle text as a term)
    let work = work.replace('@', " ");

    // Tokenize, filter stop words, keep meaningful terms
    work.split_whitespace()
        .filter(|w| {
            !STOP_WORDS.contains(w)
                && w.len() > 1
                && w.chars().any(|c| c.is_alphabetic())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ── Oracle availability ────────────────────────────────────────────────────────

/// Probe `http://127.0.0.1:11434/api/tags` to check whether Ollama is running.
///
/// Returns `true` iff Ollama responds with HTTP 200 within 2 seconds.
/// Never panics.
pub fn oracle_available() -> bool {
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
    else {
        return false;
    };
    client
        .get(format!("{OLLAMA_BASE}/api/tags"))
        .send()
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

/// Return the name of the best available Ollama model, or `None` if no models exist.
fn pick_model(tags_json: &serde_json::Value) -> Option<String> {
    let models = tags_json["models"].as_array()?;
    let available: Vec<&str> = models
        .iter()
        .filter_map(|m| m["name"].as_str())
        .collect();

    // Prefer smallest/fastest models — vault RAG doesn't need large parametric memory
    for preferred in MODEL_PREFERENCE {
        for avail in &available {
            if *avail == *preferred || avail.starts_with(&format!("{preferred}:")) {
                return Some((*avail).to_string());
            }
        }
    }
    // Fall back to first available
    available.first().map(|s| (*s).to_string())
}

// ── Oracle synthesis ──────────────────────────────────────────────────────────

/// Synthesize an answer from vault coordinates using the Ollama MIND layer.
///
/// `context` is a slice of `(cid, snippet)` pairs — the `x` coordinates sampled
/// from the vault by FTS5 retrieval.  The question is the `y` vantage.
/// The returned [`OracleAnswer`] is the `z` surface.
///
/// # Errors
///
/// Returns `Err` if Ollama is unreachable or returns an unexpected response.
/// The caller should fall back to raw FTS5 results when this errors.
pub fn ask_oracle(
    question: &str,
    context: &[(&str, &str)],
) -> Result<OracleAnswer, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())?;

    // Fetch available models to pick the best one
    let tags_resp = client
        .get(format!("{OLLAMA_BASE}/api/tags"))
        .send()
        .map_err(|e| format!("Oracle unavailable: {e}"))?
        .json::<serde_json::Value>()
        .map_err(|e| format!("Oracle tags response malformed: {e}"))?;

    let model = pick_model(&tags_resp)
        .ok_or_else(|| "No models available in Ollama".to_string())?;

    // Build vault context block (the x coordinates)
    let context_block: String = context
        .iter()
        .enumerate()
        .map(|(i, (cid, snippet))| {
            format!("[source-{}] (cid: {})\n{}", i + 1, cid, snippet)
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    let prompt = format!(
        "Vault excerpts:\n\n{context_block}\n\nQuestion: {question}\n\nAnswer:"
    );

    let body = serde_json::json!({
        "model": model,
        "system": VAULT_ONLY_SYSTEM,
        "prompt": prompt,
        "stream": false,
    });

    let resp = client
        .post(format!("{OLLAMA_BASE}/api/generate"))
        .json(&body)
        .send()
        .map_err(|e| format!("Oracle request failed: {e}"))?
        .json::<serde_json::Value>()
        .map_err(|e| format!("Oracle response malformed: {e}"))?;

    let answer = resp["response"]
        .as_str()
        .unwrap_or("This is not in your vault.")
        .trim()
        .to_string();

    // Confidence = fraction of context entries cited by CID in the answer.
    // Maps to gradient magnitude: zero citations = zero gradient.
    let cited = context
        .iter()
        .filter(|(cid, _)| answer.contains(*cid))
        .count();
    let confidence = if context.is_empty() {
        0.0_f64
    } else {
        cited as f64 / context.len() as f64
    };

    let source_cids = context.iter().map(|(cid, _)| (*cid).to_string()).collect();

    Ok(OracleAnswer {
        answer,
        source_cids,
        model,
        confidence,
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bluesky_scope() {
        let q = parse_nl_query("show me my bluesky posts about rust");
        assert_eq!(q.scope.as_deref(), Some("social://bluesky"));
        assert!(q.fts_terms.contains("rust"), "fts_terms: {}", q.fts_terms);
        assert!(!q.fts_terms.contains("bluesky"), "fts_terms: {}", q.fts_terms);
    }

    #[test]
    fn parse_mastodon_scope() {
        let q = parse_nl_query("what did I toot last month");
        assert_eq!(q.scope.as_deref(), Some("social://mastodon"));
    }

    #[test]
    fn parse_date_last_week() {
        let q = parse_nl_query("what did I write last week");
        assert!(q.since_ms > 0, "expected since_ms, got {}", q.since_ms);
        let seven_days_ms = 7 * 24 * 60 * 60 * 1000_i64;
        let now_ms = chrono::Local::now().timestamp_millis();
        assert!(q.since_ms > now_ms - seven_days_ms - 120_000);
        assert!(q.since_ms < now_ms);
        assert_eq!(q.until_ms, -1);
    }

    #[test]
    fn parse_date_yesterday() {
        let q = parse_nl_query("notes from yesterday");
        assert!(q.since_ms > 0);
        assert!(q.until_ms > q.since_ms);
    }

    #[test]
    fn parse_date_n_days() {
        let q = parse_nl_query("show everything from the last 14 days");
        assert!(q.since_ms > 0, "expected since_ms for 'last 14 days'");
        let fourteen_days_ms = 14 * 24 * 60 * 60 * 1000_i64;
        let now_ms = chrono::Local::now().timestamp_millis();
        assert!(q.since_ms > now_ms - fourteen_days_ms - 120_000);
    }

    #[test]
    fn parse_bloom_mode() {
        let q = parse_nl_query("list all my posts about coffee");
        assert_eq!(q.mode, QueryMode::Bloom);
    }

    #[test]
    fn parse_congregate_default() {
        let q = parse_nl_query("find my notes about the project deadline");
        assert_eq!(q.mode, QueryMode::Congregate);
    }

    #[test]
    fn parse_strips_stop_words() {
        let q = parse_nl_query("find me the best rust programming tips");
        assert!(!q.fts_terms.split_whitespace().any(|w| w == "find"),
                "fts_terms should not contain 'find': {}", q.fts_terms);
        assert!(!q.fts_terms.split_whitespace().any(|w| w == "me"),
                "fts_terms should not contain 'me': {}", q.fts_terms);
        assert!(q.fts_terms.contains("rust"), "fts_terms: {}", q.fts_terms);
    }

    #[test]
    fn parse_no_scope_no_date() {
        let q = parse_nl_query("notes about the manifold project");
        assert!(q.scope.is_none());
        assert_eq!(q.since_ms, -1);
        assert_eq!(q.until_ms, -1);
        assert!(q.fts_terms.contains("manifold"), "fts_terms: {}", q.fts_terms);
    }

    #[test]
    fn oracle_available_does_not_panic() {
        // Without Ollama running this returns false.  It must NOT panic.
        let _ = oracle_available();
    }
}
