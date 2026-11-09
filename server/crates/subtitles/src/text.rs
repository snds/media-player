//! Reading a subtitle's bytes as text, whatever encoding it was saved in.

/// What Windows-1252 has at 0x80 to 0x9F, where Latin-1 has control codes. The five bytes it leaves
/// unassigned stay as the replacement character.
const CP1252_HIGH: [char; 32] = [
    '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
    '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}',
    'ž', 'Ÿ',
];

/// A subtitle's bytes as text.
///
/// - A UTF-8 byte-order mark, or none and valid UTF-8: UTF-8.
/// - A UTF-16 byte-order mark: UTF-16 in that order. An odd last byte is dropped.
/// - Anything else: Windows-1252, which is what most old SubRip files are in, and which every byte
///   decodes as. A file in another single-byte encoding comes out with wrong letters, never broken text.
///
/// Control characters other than tab and line ends can't be in a subtitle's text, so they're taken out,
/// a NUL with them. The byte-order mark isn't part of the text.
pub fn decode_text(bytes: &[u8]) -> String {
    let decoded = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        utf16(rest, u16::from_le_bytes)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        utf16(rest, u16::from_be_bytes)
    } else {
        match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
        }
    };
    decoded
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect()
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| unit(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => CP1252_HIGH[usize::from(byte - 0x80)],
        other => char::from(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_with_and_without_a_mark() {
        assert_eq!(decode_text("Café".as_bytes()), "Café");
        assert_eq!(decode_text(b"\xEF\xBB\xBFCaf\xC3\xA9"), "Café");
    }

    #[test]
    fn utf16_both_ways() {
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Ça va".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode_text(&le), "Ça va");
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("Ça va".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        assert_eq!(decode_text(&be), "Ça va");
        let mut odd = le.clone();
        odd.push(0x41);
        assert_eq!(decode_text(&odd), "Ça va", "a stray last byte is dropped");
    }

    /// The usual case of a subtitle that isn't UTF-8: an old SubRip saved on Windows in Western Europe.
    #[test]
    fn anything_else_is_windows_1252() {
        assert_eq!(
            decode_text(b"Caf\xE9 \x93ol\xE9\x94 \x80 5"),
            "Café “olé” € 5"
        );
        assert_eq!(decode_text(b"\x81"), "\u{FFFD}");
    }

    #[test]
    fn control_characters_are_taken_out() {
        assert_eq!(decode_text(b"a\0b\x07c\td\r\ne"), "abc\td\r\ne");
    }
}
