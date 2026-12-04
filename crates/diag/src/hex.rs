//! Hex text as used by ECU databases and ELM adapters.

/// Parses pairs of hex digits, ignoring whitespace.
pub fn parse(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    digits
        .chunks(2)
        .map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?))
        .collect()
}

pub fn lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn nibble(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).map(|d| d as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_with_or_without_spaces() {
        assert_eq!(parse("22F190"), Some(vec![0x22, 0xF1, 0x90]));
        assert_eq!(parse("61 a2\r\n0B"), Some(vec![0x61, 0xA2, 0x0B]));
        assert_eq!(parse(""), Some(vec![]));
    }

    #[test]
    fn rejects_odd_length_and_non_hex() {
        assert_eq!(parse("123"), None);
        assert_eq!(parse("+F"), None);
        assert_eq!(parse("GG"), None);
    }

    #[test]
    fn formats_both_cases() {
        assert_eq!(lower(&[0x0B, 0x72]), "0b72");
        assert_eq!(upper(&[0x0B, 0x72]), "0B72");
    }
}
