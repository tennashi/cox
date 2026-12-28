//! Addresses as a page or a link writes them.

/// `text` with its `%XX` escapes decoded, as a `file:` address writes a
/// space or a letter beyond ASCII; an escape that is no UTF-8 is left as
/// written.
#[must_use]
pub fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escape = (bytes[index] == b'%' && index + 3 <= bytes.len())
            .then(|| std::str::from_utf8(&bytes[index + 1..index + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = escape {
            decoded.push(byte);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

/// `name` as the hash of a page's address has it, its characters past
/// ASCII's letters, digits and `-_.` written as `%` and their bytes, as
/// names and ids have `/` and `:` in them, which a hash keeps for its
/// own: what [`percent_decoded`] reads back.
#[must_use]
pub fn percent_encoded(name: &str) -> String {
    name.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{percent_decoded, percent_encoded};

    #[test]
    fn a_name_is_encoded_as_it_is_decoded() {
        assert_eq!(percent_encoded("app/use"), "app%2Fuse");
        assert_eq!(percent_encoded("Server::run"), "Server%3A%3Arun");
        assert_eq!(percent_encoded("my-map_1.2"), "my-map_1.2");
        let name = "cox/\u{6ce8}\u{6587} lost";
        assert_eq!(percent_decoded(&percent_encoded(name)), name);
    }

    #[test]
    fn escapes_are_decoded() {
        assert_eq!(
            percent_decoded("file:///home/me/my%20notes/%E8%A8%AD%E8%A8%88.md"),
            "file:///home/me/my notes/\u{8a2d}\u{8a08}.md"
        );
        assert_eq!(percent_decoded("a%zz%4"), "a%zz%4");
    }
}
