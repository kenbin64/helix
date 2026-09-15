//! Drilling DOWN: splitting a document into the parts it is made of.
//!
//! The spec calls for a lens per type — folder, text, JSON, image, PDF, binary
//! — with bytes as the universal floor. This is the text lens, which covers
//! most of what a person actually searches, plus the byte fallback that always
//! works.
//!
//! The rule that matters: a part must be addressable and meaningful on its own.
//! Splitting a document into individual characters is technically a descent and
//! practically useless, so each lens stops at the smallest unit somebody would
//! actually want to look at, and the byte view is offered explicitly rather
//! than reached by accident.

/// One part of a document, at the level below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
	/// Where this part begins in the parent, as a character offset.
	pub offset: usize,
	/// What to call it: a heading, a line number, a key.
	pub label: String,
	/// The part itself.
	pub text: String,
}

/// How a document was split, so the caller can say so rather than implying a
/// structure that was not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
	/// Markdown headings.
	Headings,
	/// Blank-line separated blocks.
	Paragraphs,
	/// Individual lines.
	Lines,
	/// The document is small enough that it has no useful parts.
	Whole,
}

impl PartKind {
	/// A phrase for the interface, so the split names itself.
	pub fn describe(&self) -> &'static str {
		match self {
			Self::Headings   => "sections",
			Self::Paragraphs => "paragraphs",
			Self::Lines      => "lines",
			Self::Whole      => "whole",
		}
	}
}

/// Upper bound on parts returned in one descent. A ten thousand line file
/// descends to a usable list, not to ten thousand rows nobody will read.
const MAX_PARTS: usize = 200;

/// Split a document into its parts, preferring the most structural division
/// the text actually supports.
pub fn split(text: &str) -> (PartKind, Vec<Part>) {
	if text.trim().is_empty() {
		return (PartKind::Whole, Vec::new());
	}

	let headings = by_headings(text);
	if headings.len() >= 2 {
		return (PartKind::Headings, cap(headings));
	}

	let paragraphs = by_paragraphs(text);
	if paragraphs.len() >= 2 {
		return (PartKind::Paragraphs, cap(paragraphs));
	}

	let lines = by_lines(text);
	if lines.len() >= 2 {
		return (PartKind::Lines, cap(lines));
	}

	(PartKind::Whole, Vec::new())
}

/// Markdown headings. The heading itself becomes the label, so the descent
/// reads like a table of contents rather than a list of offsets.
fn by_headings(text: &str) -> Vec<Part> {
	let mut parts: Vec<Part> = Vec::new();
	let mut current: Option<(usize, String, String)> = None;
	let mut offset = 0usize;

	for line in text.lines() {
		let trimmed = line.trim_start();
		let is_heading = trimmed.starts_with('#')
			&& trimmed.trim_start_matches('#').starts_with(' ');

		if is_heading {
			if let Some((start, label, body)) = current.take() {
				parts.push(Part { offset: start, label, text: body.trim_end().to_string() });
			}
			let label = trimmed.trim_start_matches('#').trim().to_string();
			current = Some((offset, label, String::new()));
		} else if let Some((_, _, body)) = current.as_mut() {
			body.push_str(line);
			body.push('\n');
		}
		offset += line.chars().count() + 1;
	}

	if let Some((start, label, body)) = current {
		parts.push(Part { offset: start, label, text: body.trim_end().to_string() });
	}
	parts
}

fn by_paragraphs(text: &str) -> Vec<Part> {
	let mut parts = Vec::new();
	let mut offset = 0usize;
	for block in text.split("\n\n") {
		let trimmed = block.trim();
		if !trimmed.is_empty() {
			parts.push(Part {
				offset,
				label: first_words(trimmed, 8),
				text: trimmed.to_string(),
			});
		}
		offset += block.chars().count() + 2;
	}
	parts
}

fn by_lines(text: &str) -> Vec<Part> {
	let mut parts = Vec::new();
	let mut offset = 0usize;
	for (i, line) in text.lines().enumerate() {
		if !line.trim().is_empty() {
			parts.push(Part {
				offset,
				label: format!("line {}", i + 1),
				text: line.to_string(),
			});
		}
		offset += line.chars().count() + 1;
	}
	parts
}

/// The universal floor. Always available, never reached by accident.
pub fn bytes(text: &str, from: usize, count: usize) -> Vec<(usize, u8, char)> {
	text.bytes()
		.enumerate()
		.skip(from)
		.take(count)
		.map(|(i, b)| (i, b, if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }))
		.collect()
}

fn first_words(text: &str, count: usize) -> String {
	let words: Vec<&str> = text.split_whitespace().take(count).collect();
	let joined = words.join(" ");
	if joined.chars().count() > 70 {
		joined.chars().take(70).collect::<String>() + "…"
	} else {
		joined
	}
}

fn cap(mut parts: Vec<Part>) -> Vec<Part> {
	parts.truncate(MAX_PARTS);
	parts
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn markdown_splits_into_sections_named_by_heading() {
		let (kind, parts) = split("# One\nalpha\n\n# Two\nbeta\n");
		assert_eq!(kind, PartKind::Headings);
		assert_eq!(parts.len(), 2);
		assert_eq!(parts[0].label, "One");
		assert_eq!(parts[1].label, "Two");
		assert!(parts[0].text.contains("alpha"));
	}

	#[test]
	fn a_hash_without_a_space_is_not_a_heading() {
		// "#include" and "#1234" are not sections.
		let (kind, _) = split("#include <stdio.h>\n#define X 1\nbody text here\n");
		assert_ne!(kind, PartKind::Headings);
	}

	#[test]
	fn prose_splits_into_paragraphs() {
		let (kind, parts) = split("First block of text.\n\nSecond block of text.");
		assert_eq!(kind, PartKind::Paragraphs);
		assert_eq!(parts.len(), 2);
		assert!(parts[0].label.starts_with("First"));
	}

	#[test]
	fn a_list_splits_into_lines() {
		let (kind, parts) = split("alpha\nbeta\ngamma");
		assert_eq!(kind, PartKind::Lines);
		assert_eq!(parts.len(), 3);
		assert_eq!(parts[1].label, "line 2");
	}

	#[test]
	fn something_indivisible_says_so_rather_than_inventing_parts() {
		let (kind, parts) = split("just one line");
		assert_eq!(kind, PartKind::Whole);
		assert!(parts.is_empty());
		let (empty_kind, empty_parts) = split("   \n  ");
		assert_eq!(empty_kind, PartKind::Whole);
		assert!(empty_parts.is_empty());
	}

	#[test]
	fn descent_is_bounded() {
		let big: String = (0..5000).map(|i| format!("line {i}\n")).collect();
		let (kind, parts) = split(&big);
		assert_eq!(kind, PartKind::Lines);
		assert!(parts.len() <= MAX_PARTS, "a huge file must not descend to a huge list");
	}

	#[test]
	fn offsets_point_back_into_the_parent() {
		let text = "# A\nfirst\n\n# B\nsecond\n";
		let (_, parts) = split(text);
		for part in &parts {
			assert!(part.offset < text.chars().count(),
				"an offset must address a real position in the parent");
		}
		assert!(parts[1].offset > parts[0].offset, "parts are ordered by position");
	}

	#[test]
	fn the_byte_floor_always_works() {
		let view = bytes("hi\n", 0, 8);
		assert_eq!(view.len(), 3);
		assert_eq!(view[0], (0, b'h', 'h'));
		assert_eq!(view[2].2, '.', "a control byte is shown as a dot, not printed");
	}
}
