//! Lowercase hex, for the tokens and tickets that name a request.

/// `bytes` as lowercase hex: two characters per byte.
///
/// Tokens are compared as text and pasted into URLs, so the spelling is one
/// fixed case; a second copy of this loop is how two tokens once differed in
/// case for the same bytes.
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn bytes_become_two_lowercase_characters_each() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    }
}
