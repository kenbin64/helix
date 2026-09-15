//! What a media file is made of, read from the file itself.
//!
//! Descending into a photograph should not show a paragraph describing it. It
//! should show what the file actually contains: its dimensions, when it was
//! taken, what took it. Those facts live inside the bytes, put there by the
//! camera, and reading them needs no decoding of the image itself.
//!
//! This is the bloom direction for media: one file separated into its parts.
//! The same facts also become lenses, which is the seed direction, so every
//! photograph from one camera gathers into a group without anybody tagging
//! anything.
//!
//! Hand-rolled parsers, no image crate. Only headers are read, so a
//! forty-megabyte photograph costs the same as a small one.

/// One fact about a file, in the order it should be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
	/// What to call it: "dimensions", "taken", "camera".
	pub label: String,
	/// The value, already formatted for a person.
	pub value: String,
	/// True when this fact is worth grouping by, so the caller can turn it
	/// into a lens. Dimensions group poorly; a camera model groups well.
	pub groupable: bool,
}

impl Fact {
	fn plain(label: &str, value: impl Into<String>) -> Self {
		Self { label: label.into(), value: value.into(), groupable: false }
	}
	fn group(label: &str, value: impl Into<String>) -> Self {
		Self { label: label.into(), value: value.into(), groupable: true }
	}
}

/// Read what can be read. An unreadable or unrecognised file yields nothing,
/// which is an honest answer rather than an error.
pub fn read(bytes: &[u8]) -> Vec<Fact> {
	if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
		return png(bytes);
	}
	if bytes.len() >= 3 && bytes[..2] == [0xFF, 0xD8] {
		return jpeg(bytes);
	}
	if bytes.len() >= 5 && &bytes[..5] == b"%PDF-" {
		return pdf(bytes);
	}
	Vec::new()
}

// ── PNG ──────────────────────────────────────────────────────────────────────

/// The IHDR chunk is always first and always thirteen bytes: width, height,
/// bit depth, colour type, then three fields nobody needs here.
fn png(bytes: &[u8]) -> Vec<Fact> {
	let mut out = Vec::new();
	if bytes.len() < 33 {
		return out;
	}
	// 8 magic + 4 length + 4 type "IHDR" = data starts at 16.
	if &bytes[12..16] != b"IHDR" {
		return out;
	}
	let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
	let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
	let depth = bytes[24];
	let colour = match bytes[25] {
		0 => "greyscale",
		2 => "truecolour",
		3 => "indexed",
		4 => "greyscale with alpha",
		6 => "truecolour with alpha",
		_ => "unknown",
	};

	out.push(Fact::plain("dimensions", format!("{width} x {height}")));
	out.push(Fact::group("shape", shape_of(width, height)));
	out.push(Fact::plain("colour", format!("{colour}, {depth}-bit")));
	out
}

// ── JPEG ─────────────────────────────────────────────────────────────────────

/// Walk the marker segments for the frame header, and for an EXIF block if the
/// camera left one.
fn jpeg(bytes: &[u8]) -> Vec<Fact> {
	let mut out = Vec::new();
	let mut i = 2usize;

	while i + 4 < bytes.len() {
		if bytes[i] != 0xFF {
			i += 1;
			continue;
		}
		let marker = bytes[i + 1];
		// Standalone markers carry no length.
		if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
			i += 2;
			continue;
		}
		if marker == 0xDA || marker == 0xD9 {
			break; // start of scan: the image data, nothing more to read
		}
		let length = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
		if length < 2 || i + 2 + length > bytes.len() {
			break;
		}
		let segment = &bytes[i + 4..i + 2 + length];

		// A frame header: precision, height, width.
		let is_frame = matches!(marker,
			0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
		if is_frame && segment.len() >= 5 {
			let height = u16::from_be_bytes([segment[1], segment[2]]) as u32;
			let width  = u16::from_be_bytes([segment[3], segment[4]]) as u32;
			out.push(Fact::plain("dimensions", format!("{width} x {height}")));
			out.push(Fact::group("shape", shape_of(width, height)));
		}

		// APP1 carrying EXIF.
		if marker == 0xE1 && segment.len() > 6 && &segment[..6] == b"Exif\0\0" {
			out.extend(exif(&segment[6..]));
		}

		i += 2 + length;
	}

	out
}

/// Minimal TIFF/EXIF reader: byte order, IFD0, and the handful of tags that
/// are worth showing or grouping by.
fn exif(tiff: &[u8]) -> Vec<Fact> {
	let mut out = Vec::new();
	if tiff.len() < 8 {
		return out;
	}
	let big_endian = match &tiff[..2] {
		b"MM" => true,
		b"II" => false,
		_ => return out,
	};
	let u16_at = |b: &[u8], o: usize| -> u16 {
		if o + 2 > b.len() { return 0; }
		if big_endian { u16::from_be_bytes([b[o], b[o + 1]]) }
		else { u16::from_le_bytes([b[o], b[o + 1]]) }
	};
	let u32_at = |b: &[u8], o: usize| -> u32 {
		if o + 4 > b.len() { return 0; }
		if big_endian { u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
		else { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
	};

	if u16_at(tiff, 2) != 42 {
		return out;
	}

	// Read one IFD, collecting the tags we care about. `sub` receives the
	// offset of an Exif sub-IFD when one is present.
	let mut read_ifd = |offset: usize, out: &mut Vec<Fact>| -> Option<usize> {
		if offset + 2 > tiff.len() { return None; }
		let count = u16_at(tiff, offset) as usize;
		let mut sub = None;
		for entry in 0..count {
			let at = offset + 2 + entry * 12;
			if at + 12 > tiff.len() { break; }
			let tag = u16_at(tiff, at);
			let kind = u16_at(tiff, at + 2);
			let len = u32_at(tiff, at + 4) as usize;
			let value_at = at + 8;

			// ASCII strings: either inline (<=4 bytes) or at an offset.
			let ascii = |b: &[u8]| -> String {
				let start = if len <= 4 { value_at } else { u32_at(b, value_at) as usize };
				if start >= b.len() { return String::new(); }
				let end = (start + len).min(b.len());
				String::from_utf8_lossy(&b[start..end])
					.trim_end_matches('\0').trim().to_string()
			};

			match tag {
				0x010F if kind == 2 => {
					let v = ascii(tiff);
					if !v.is_empty() { out.push(Fact::group("camera make", v)); }
				}
				0x0110 if kind == 2 => {
					let v = ascii(tiff);
					if !v.is_empty() { out.push(Fact::group("camera model", v)); }
				}
				0x9003 | 0x0132 if kind == 2 => {
					let v = ascii(tiff);
					if !v.is_empty() {
						// "2026:05:21 05:30:30" -> an ISO date, so it lands on
						// the same lens as a date written in a document.
						let iso = v.get(..10).map(|d| d.replace(':', "-"))
							.unwrap_or_default();
						out.push(Fact::group("taken", iso));
					}
				}
				0x8769 => sub = Some(u32_at(tiff, value_at) as usize),
				_ => {}
			}
		}
		sub
	};

	let ifd0 = u32_at(tiff, 4) as usize;
	if let Some(exif_ifd) = read_ifd(ifd0, &mut out) {
		read_ifd(exif_ifd, &mut out);
	}
	out
}

// ── PDF ──────────────────────────────────────────────────────────────────────

/// Version, and a page count taken from the catalogue when it is stated
/// plainly. A compressed cross-reference stream hides it, and then no count is
/// offered rather than a guessed one.
fn pdf(bytes: &[u8]) -> Vec<Fact> {
	let mut out = Vec::new();
	let version: String = bytes[5..].iter().take(3)
		.map(|&b| b as char).collect();
	out.push(Fact::plain("format", format!("PDF {version}")));

	let head = &bytes[..bytes.len().min(400_000)];
	let text = String::from_utf8_lossy(head);
	if let Some(pos) = text.find("/Count ") {
		let digits: String = text[pos + 7..].chars()
			.take_while(|c| c.is_ascii_digit()).collect();
		if let Ok(pages) = digits.parse::<u32>() {
			if pages > 0 && pages < 100_000 {
				out.push(Fact::plain("pages", pages.to_string()));
			}
		}
	}
	out
}

// ── shared ───────────────────────────────────────────────────────────────────

/// A groupable description of proportions. "3024 x 4032" groups with nothing;
/// "portrait" gathers every portrait photograph in the vault.
fn shape_of(width: u32, height: u32) -> &'static str {
	if width == 0 || height == 0 { return "unknown"; }
	let ratio = width as f64 / height as f64;
	if ratio > 1.15 { "landscape" }
	else if ratio < 0.87 { "portrait" }
	else { "square" }
}

#[cfg(test)]
mod tests {
	use super::*;

	fn png_header(width: u32, height: u32, depth: u8, colour: u8) -> Vec<u8> {
		let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
		b.extend_from_slice(&13u32.to_be_bytes());
		b.extend_from_slice(b"IHDR");
		b.extend_from_slice(&width.to_be_bytes());
		b.extend_from_slice(&height.to_be_bytes());
		b.push(depth);
		b.push(colour);
		b.extend_from_slice(&[0, 0, 0]);
		b.extend_from_slice(&[0, 0, 0, 0]); // crc
		b
	}

	#[test]
	fn a_png_reports_its_real_dimensions() {
		let facts = read(&png_header(1920, 1080, 8, 6));
		assert_eq!(facts[0].label, "dimensions");
		assert_eq!(facts[0].value, "1920 x 1080");
		assert!(facts.iter().any(|f| f.value == "truecolour with alpha, 8-bit"));
	}

	#[test]
	fn proportions_group_where_exact_sizes_would_not() {
		assert_eq!(shape_of(1920, 1080), "landscape");
		assert_eq!(shape_of(3024, 4032), "portrait");
		assert_eq!(shape_of(1000, 1000), "square");
		let facts = read(&png_header(1920, 1080, 8, 6));
		let shape = facts.iter().find(|f| f.label == "shape").expect("a shape fact");
		assert!(shape.groupable, "shape is worth gathering by");
		let dims = facts.iter().find(|f| f.label == "dimensions").expect("dimensions");
		assert!(!dims.groupable, "an exact size gathers nothing");
	}

	#[test]
	fn a_truncated_png_yields_nothing_rather_than_guessing() {
		let short = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];
		assert!(read(&short).is_empty());
	}

	#[test]
	fn an_unrecognised_file_yields_nothing() {
		assert!(read(b"just some text").is_empty());
		assert!(read(&[]).is_empty());
	}

	#[test]
	fn a_jpeg_frame_header_gives_dimensions() {
		// SOI, then SOF0 with precision, height 600, width 800.
		let mut b = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
		b.extend_from_slice(&600u16.to_be_bytes());
		b.extend_from_slice(&800u16.to_be_bytes());
		b.extend_from_slice(&[0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
		b.extend_from_slice(&[0xFF, 0xD9]);
		let facts = read(&b);
		assert_eq!(facts[0].value, "800 x 600");
	}

	#[test]
	fn exif_dates_normalise_to_the_same_shape_as_document_dates() {
		// EXIF writes "2026:05:21 05:30:30"; a document writes "2026-05-21".
		// They must land on one lens or a photo never groups with its notes.
		let mut tiff = b"II\x2a\x00\x08\x00\x00\x00".to_vec();
		tiff.extend_from_slice(&1u16.to_le_bytes());        // one entry
		tiff.extend_from_slice(&0x0132u16.to_le_bytes());   // DateTime
		tiff.extend_from_slice(&2u16.to_le_bytes());        // ASCII
		tiff.extend_from_slice(&20u32.to_le_bytes());       // length
		tiff.extend_from_slice(&26u32.to_le_bytes());       // offset
		tiff.extend_from_slice(&0u32.to_le_bytes());        // next IFD
		tiff.extend_from_slice(b"2026:05:21 05:30:30\0");
		let facts = exif(&tiff);
		let taken = facts.iter().find(|f| f.label == "taken").expect("a taken fact");
		assert_eq!(taken.value, "2026-05-21");
		assert!(taken.groupable);
	}

	#[test]
	fn a_pdf_states_its_version() {
		let facts = read(b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>");
		assert_eq!(facts[0].value, "PDF 1.7");
	}

	#[test]
	fn a_pdf_page_count_is_read_when_stated() {
		let facts = read(b"%PDF-1.4\n<< /Type /Pages /Count 12 /Kids [] >>");
		assert!(facts.iter().any(|f| f.label == "pages" && f.value == "12"));
	}
}
