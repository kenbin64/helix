//! Lens extraction: turning a document into the shared properties it carries.
//!
//! # Why this exists
//!
//! `traverse` seeds from FTS and then walks outward along *shared* `y` lenses.
//! Until now `ingest_text` wrote exactly one point per document with `y` set to
//! the file path, so every lens was unique to one document and the graph had no
//! edges at all. Measured on this repository: 75 points, 75 distinct lenses,
//! zero lenses shared by more than one point, and every traversal returning
//! nothing beyond `hop=0`.
//!
//! The query engine was never the problem. The data had no dimensions.
//!
//! A lens here is any property two documents can have in common: the folder
//! they sit in, the file type, an email address, a host, a date, an identifier,
//! a recurring proper noun. Emit those and the same `traverse` starts returning
//! `hop=1` and beyond, because there is finally somewhere to climb.
//!
//! # The discipline
//!
//! Noise is the whole risk. A lens that everything shares connects everything to
//! everything, which is the same as connecting nothing: the traversal returns
//! the corpus and tells you less than the search did. So every extractor here
//! prefers precision over recall, each kind is capped per document, and generic
//! words are refused outright. It is better to miss an edge than to invent one.
//!
//! No regex dependency: these are hand-rolled scanners over `char`s.

/// Upper bound on lenses emitted for a single document, across all kinds.
const MAX_LENSES_PER_DOC: usize = 64;

/// Per-kind caps. A document quoting four hundred addresses should not carry
/// four hundred edges.
const MAX_EMAILS: usize = 12;
const MAX_HOSTS: usize = 12;
const MAX_DATES: usize = 12;
const MAX_IDENTS: usize = 16;
const MAX_TERMS: usize = 12;

/// Words that are capitalised constantly and mean nothing as a connection.
/// Without this, `term:The` becomes an edge between every document ever written.
const STOPWORDS: &[&str] = &[
    "the", "this", "that", "these", "those", "there", "their", "them", "then",
    "and", "but", "for", "from", "with", "without", "within", "into", "onto",
    "you", "your", "yours", "our", "ours", "its", "his", "her", "hers",
    "what", "when", "where", "which", "while", "who", "whom", "why", "how",
    "all", "any", "both", "each", "few", "more", "most", "other", "some",
    "such", "only", "own", "same", "than", "too", "very", "can", "will",
    "just", "should", "now", "also", "here", "have", "has", "had", "been",
    "was", "were", "are", "not", "one", "two", "three", "first", "last",
    "new", "old", "next", "prev", "previous", "if", "else", "return",
    "note", "todo", "example", "default", "true", "false", "null", "none",
];

fn is_stopword(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    STOPWORDS.contains(&lower.as_str())
}

/// Reserved prefix marking a point as an EDGE rather than a document.
///
/// Every query that reconstructs documents (`all_entries`, `search`,
/// `search_since`) excludes these, because a file carrying twelve lenses would
/// otherwise be returned twelve times. `traverse` is the one caller that wants
/// them, since they are the only thing it can walk along.
pub const LENS_PREFIX: &str = "lens:";

/// Everything a document can be connected by. Deduplicated, capped, sorted so
/// the same input always produces the same lenses in the same order.
pub fn extract(source: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    out.extend(structural(source));
    out.extend(emails(text));
    out.extend(hosts(text));
    out.extend(dates(text));
    out.extend(identifiers(text));
    out.extend(terms(text));

    out.sort();
    out.dedup();
    out.truncate(MAX_LENSES_PER_DOC);
    out.iter().map(|l| format!("{LENS_PREFIX}{l}")).collect()
}

/// Lenses from the path alone. These cost nothing and are never wrong: two
/// files in one folder genuinely share that folder.
fn structural(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let normalised = source.replace('\\', "/");

    if let Some(cut) = normalised.rfind('/') {
        let dir = normalised[..cut].trim_start_matches("./");
        if !dir.is_empty() {
            out.push(format!("dir:{dir}"));
        }
    }

    let name = normalised.rsplit('/').next().unwrap_or(&normalised);
    if let Some(dot) = name.rfind('.') {
        let ext = &name[dot + 1..];
        // A "." in a name is not always an extension. "helix-v0.0.46" ends in
        // ".46", which is alphanumeric and short, so a naive check made "46" a
        // file type. A real extension starts with a letter.
        let starts_alpha = ext.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
        if starts_alpha && ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            out.push(format!("ext:{}", ext.to_ascii_lowercase()));
        }
    }

    out
}

fn is_email_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

/// Email addresses. The highest-signal lens there is: two documents naming the
/// same address are almost always genuinely related.
fn emails(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();

    for (i, &c) in chars.iter().enumerate() {
        if c != '@' || i == 0 || i + 1 >= chars.len() {
            continue;
        }
        let mut start = i;
        while start > 0 && is_email_char(chars[start - 1]) {
            start -= 1;
        }
        let mut end = i + 1;
        while end < chars.len() && is_email_char(chars[end]) {
            end += 1;
        }
        if start == i || end == i + 1 {
            continue;
        }
        let local: String = chars[start..i].iter().collect();
        let domain: String = chars[i + 1..end].iter().collect();
        // A domain needs a dot with something either side of it.
        if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
            continue;
        }
        if local.is_empty() || domain.len() < 4 {
            continue;
        }
        out.push(format!("email:{}@{}", local.to_ascii_lowercase(), domain.to_ascii_lowercase()));
        if out.len() >= MAX_EMAILS * 4 {
            break;
        }
    }

    cap(out, MAX_EMAILS)
}

/// Hosts from URLs. The host, not the full URL: two documents citing different
/// pages on one site ARE related, and full URLs would almost never match.
fn hosts(text: &str) -> Vec<String> {
    let mut out = Vec::new();

    for marker in ["http://", "https://"] {
        let mut rest = text;
        while let Some(pos) = rest.find(marker) {
            let after = &rest[pos + marker.len()..];
            let end = after
                .find(|c: char| c == '/' || c == ')' || c == ']' || c == '"' || c == '\''
                    || c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(after.len());
            let host = after[..end].trim_end_matches('.').to_ascii_lowercase();
            if host.contains('.') && host.len() >= 4 {
                out.push(format!("host:{host}"));
            }
            rest = &after[end.min(after.len())..];
            if out.len() >= MAX_HOSTS * 4 {
                break;
            }
        }
    }

    cap(out, MAX_HOSTS)
}

/// ISO dates, and the common slashed forms normalised to ISO so that
/// 2026-09-14 and 09/14/2026 land on the same lens.
fn dates(text: &str) -> Vec<String> {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let digits = |s: &[char]| s.iter().all(|c| c.is_ascii_digit());

    let mut i = 0usize;
    while i + 9 < bytes.len() + 1 && i + 10 <= bytes.len() {
        let window = &bytes[i..i + 10];
        let sep_iso = window[4] == '-' && window[7] == '-';
        let sep_slash = window[4] == '/' && window[7] == '/';
        if (sep_iso || sep_slash)
            && digits(&window[0..4]) && digits(&window[5..7]) && digits(&window[8..10])
        {
            let year: String = window[0..4].iter().collect();
            let month: String = window[5..7].iter().collect();
            let day: String = window[8..10].iter().collect();
            if plausible_date(&year, &month, &day) {
                out.push(format!("date:{year}-{month}-{day}"));
            }
            i += 10;
            continue;
        }
        // US style: MM/DD/YYYY
        if window[2] == '/' && window[5] == '/'
            && digits(&window[0..2]) && digits(&window[3..5]) && digits(&window[6..10])
        {
            let month: String = window[0..2].iter().collect();
            let day: String = window[3..5].iter().collect();
            let year: String = window[6..10].iter().collect();
            if plausible_date(&year, &month, &day) {
                out.push(format!("date:{year}-{month}-{day}"));
            }
            i += 10;
            continue;
        }
        i += 1;
    }

    cap(out, MAX_DATES)
}

fn plausible_date(year: &str, month: &str, day: &str) -> bool {
    let (y, m, d) = (
        year.parse::<u32>().unwrap_or(0),
        month.parse::<u32>().unwrap_or(0),
        day.parse::<u32>().unwrap_or(0),
    );
    (1900..=2999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)
}

/// Identifiers: invoice numbers, ticket keys, order references, hashes.
///
/// The shape that matters is a token mixing letters and digits, or an explicit
/// KEY-1234 form. A bare number is refused: "2" is not an identifier, and
/// treating it as one connects every document containing the digit 2.
fn identifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();

    for raw in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
        let token = raw.trim_matches(|c| c == '-' || c == '_');
        if token.len() < 5 || token.len() > 64 {
            continue;
        }
        let has_digit = token.chars().any(|c| c.is_ascii_digit());
        let has_alpha = token.chars().any(|c| c.is_ascii_alphabetic());
        if !(has_digit && has_alpha) {
            continue;
        }
        // Refuse things that are mostly digits with a stray letter, and words
        // with a single trailing digit ("figure2"), which are not references.
        let digit_count = token.chars().filter(|c| c.is_ascii_digit()).count();
        if digit_count < 2 {
            continue;
        }
        // A hyphen or underscore, or an all-caps prefix, is what distinguishes
        // a reference from an ordinary identifier in prose.
        let structured = token.contains('-') || token.contains('_');
        let shouty = token.chars().take(3).all(|c| c.is_ascii_uppercase());
        let hashlike = token.len() >= 16 && digit_count * 3 >= token.len();
        if !(structured || shouty || hashlike) {
            continue;
        }
        out.push(format!("ident:{}", token.to_ascii_lowercase()));
        if out.len() >= MAX_IDENTS * 6 {
            break;
        }
    }

    cap(out, MAX_IDENTS)
}

/// Recurring proper nouns. The loosest extractor here, so it is the most
/// tightly bounded: a term must be capitalised, long enough to be meaningful,
/// not a stopword, and appear at least twice in the document. Appearing twice
/// is what separates a subject from a passing mention.
fn terms(text: &str) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();

    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if raw.len() < 4 || raw.len() > 32 {
            continue;
        }
        let mut chars = raw.chars();
        let first = match chars.next() {
            Some(c) => c,
            None => continue,
        };
        if !first.is_uppercase() {
            continue;
        }
        // All-caps runs are handled by `identifiers`; here we want Proper Nouns.
        if raw.chars().all(|c| c.is_uppercase()) && raw.len() > 5 {
            continue;
        }
        if !raw.chars().all(|c| c.is_alphabetic()) {
            continue;
        }
        if is_stopword(raw) {
            continue;
        }
        let key = raw.to_ascii_lowercase();
        match counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => counts.push((key, 1)),
        }
    }

    counts.retain(|(_, n)| *n >= 2);
    // Most frequent first, then alphabetical, so the cap keeps the strongest.
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts.truncate(MAX_TERMS);
    counts.into_iter().map(|(k, _)| format!("term:{k}")).collect()
}

/// Deduplicate preserving strength order, then cap.
fn cap(mut values: Vec<String>, limit: usize) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    values.retain(|v| {
        if seen.contains(v) {
            false
        } else {
            seen.push(v.clone());
            true
        }
    });
    values.truncate(limit);
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_and_extension_are_shared_lenses() {
        let a = extract("./docs/spec.md", "");
        let b = extract("./docs/notes.md", "");
        assert!(a.contains(&"lens:dir:docs".to_string()));
        assert!(b.contains(&"lens:dir:docs".to_string()));
        assert!(a.contains(&"lens:ext:md".to_string()));
        // The whole point: two different files share a lens.
        assert!(a.iter().any(|l| b.contains(l)));
    }

    #[test]
    fn version_fragments_are_not_file_types() {
        let out = structural("./releases/helix-v0.0.46");
        assert!(!out.iter().any(|l| l.starts_with("ext:")));
    }

    #[test]
    fn emails_are_found_and_normalised() {
        let out = emails("Write to Ken.Bingham@Example.COM about it.");
        assert_eq!(out, vec!["email:ken.bingham@example.com".to_string()]);
    }

    #[test]
    fn an_at_sign_alone_is_not_an_email() {
        assert!(emails("rates @ 5% and @mentions").is_empty());
        assert!(emails("a@b").is_empty()); // no dot in the domain
    }

    #[test]
    fn hosts_come_from_urls_without_the_path() {
        let out = hosts("see https://github.com/kenbin64/helix and http://example.org/x");
        assert!(out.contains(&"host:github.com".to_string()));
        assert!(out.contains(&"host:example.org".to_string()));
    }

    #[test]
    fn two_pages_on_one_site_share_a_host_lens() {
        let a = hosts("https://github.com/a/one");
        let b = hosts("https://github.com/b/two");
        assert_eq!(a, b);
    }

    #[test]
    fn dates_normalise_to_iso() {
        let iso = dates("committed 2026-09-14 by hand");
        let us = dates("committed 09/14/2026 by hand");
        assert_eq!(iso, vec!["date:2026-09-14".to_string()]);
        assert_eq!(us, iso, "both spellings must land on one lens");
    }

    #[test]
    fn impossible_dates_are_refused() {
        assert!(dates("version 2026-99-99").is_empty());
        assert!(dates("ratio 1234-56-78").is_empty());
    }

    #[test]
    fn identifiers_need_structure_not_just_a_digit() {
        assert!(identifiers("see INV-4471 for detail")
            .contains(&"ident:inv-4471".to_string()));
        assert!(identifiers("see figure2 and page3").is_empty(),
            "a word with one trailing digit is not a reference");
        assert!(identifiers("the year 2026 alone").is_empty(),
            "a bare number is not an identifier");
    }

    #[test]
    fn terms_require_repetition() {
        let once = terms("Palladium appeared once in this sentence.");
        assert!(once.is_empty(), "a passing mention is not a subject");
        let twice = terms("Palladium matters. Palladium again.");
        assert!(twice.contains(&"term:palladium".to_string()));
    }

    #[test]
    fn common_capitalised_words_are_refused() {
        let out = terms("This is a test. This is another test. That was That.");
        assert!(!out.iter().any(|t| t == "term:this" || t == "term:that"),
            "stopwords would connect every document to every other");
    }

    #[test]
    fn output_is_bounded_and_deterministic() {
        let mut text = String::new();
        for i in 0..500 {
            text.push_str(&format!("user{i}@example.com REF-{i}00 Subject{i} Subject{i} "));
        }
        let first = extract("./a/b.txt", &text);
        let second = extract("./a/b.txt", &text);
        assert_eq!(first, second, "same input, same lenses");
        assert!(first.len() <= MAX_LENSES_PER_DOC);
    }

    #[test]
    fn an_empty_document_still_yields_its_structure() {
        let out = extract("./notes/empty.md", "");
        assert!(out.contains(&"lens:dir:notes".to_string()));
        assert!(out.contains(&"lens:ext:md".to_string()));
    }
}
