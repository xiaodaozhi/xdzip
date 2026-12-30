//! Strict text conversions and whitespace-only JSON edits for verified entry copies.
use encoding_rs::{BIG5, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};

/// Recognize binary file headers that must bypass automatic text detection.
pub fn has_binary_header(bytes: &[u8]) -> bool {
    [b"%PDF-".as_slice(), b"PK\x03\x04", b"\x7fELF", b"!<arch>\n"]
        .into_iter()
        .any(|header| bytes.starts_with(header))
}

fn codec(label: &str) -> Option<&'static Encoding> {
    [GB18030, BIG5, SHIFT_JIS, WINDOWS_1252]
        .into_iter()
        .find(|codec| codec.name().eq_ignore_ascii_case(label))
}

/// Decode a complete chunk without replacements. Only the caller knows whether
/// a trailing partial character can be retried at the next page boundary.
pub fn decode(bytes: &[u8], label: &str) -> Option<String> {
    codec(label)?
        .decode_without_bom_handling_and_without_replacement(bytes)
        .map(|s| s.into_owned())
}

/// Some legacy code pages have aliases. Reject mappings that change the
/// original Unicode characters as well as unrepresentable characters.
pub fn encode(text: &str, label: &str) -> Option<Vec<u8>> {
    let encoding = codec(label)?;
    let (bytes, _, failed) = encoding.encode(text);
    if failed || encoding.decode_without_bom_handling_and_without_replacement(&bytes)? != text {
        return None;
    }
    Some(bytes.into_owned())
}

/// Validate before indenting. Never serialize a value tree back to the user:
/// its keys, duplicate fields, numeric precision and escapes may have changed.
pub fn pretty_json(text: &str) -> Option<String> {
    const MAX: usize = 1024 * 1024;
    if text.len() > MAX {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(text).ok()?;
    let mut out = String::with_capacity(text.len());
    let (mut depth, mut quoted, mut escaped) = (0, false, false);
    let mut previous = ' ';
    for c in text.chars() {
        if out.len() > 4 * MAX {
            return None;
        }
        if quoted {
            out.push(c);
            if !escaped && c == '"' {
                quoted = false;
            }
            escaped = !escaped && c == '\\';
        } else {
            if c.is_ascii_whitespace() {
                continue;
            }
            let closing = matches!(c, '}' | ']');
            if closing {
                depth -= 1;
            }
            let opened = matches!(previous, '{' | '[');
            if previous == ',' || opened != closing {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', depth * 2));
            }
            out.push(c);
            match c {
                '"' => quoted = true,
                '{' | '[' => depth += 1,
                ':' => out.push(' '),
                _ => {}
            }
        }
        previous = c;
    }
    if text.ends_with('\n') {
        out.push('\n');
    }
    (out.len() <= 4 * MAX).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_are_strict_and_reversible() {
        for (label, sample) in [
            ("GB18030", "中文😀"),
            ("Big5", "繁體"),
            ("Shift_JIS", "東京"),
            ("windows-1252", "café €"),
        ] {
            let bytes = encode(sample, label).unwrap();
            assert_eq!(decode(&bytes, label).unwrap(), sample);
        }
        assert!(encode("中文", "windows-1252").is_none());
        assert!(encode("¥", "Shift_JIS").is_none());
        assert!(decode(&[0x81], "GB18030").is_none());
    }

    #[test]
    fn json_changes_only_layout() {
        let source = r#"{"z":9007199254740993,"z":"a, \", }","x":[{},1.00]}"#;
        assert_eq!(
            pretty_json(source).unwrap(),
            r#"{
  "z": 9007199254740993,
  "z": "a, \", }",
  "x": [
    {},
    1.00
  ]
}"#
        );
        assert_eq!(pretty_json(" [ ]\n").unwrap(), "[]\n");
        assert!(pretty_json("[1,]").is_none());
        assert!(pretty_json(&" ".repeat(1024 * 1024 + 1)).is_none());
    }
}
