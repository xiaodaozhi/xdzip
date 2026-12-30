//! Strict text conversions and whitespace-only JSON edits for verified entry copies.
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{
    BIG5, Encoding, GB18030, GBK, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252,
};
use std::borrow::Cow;

/// Named text types do not depend on the host's MIME database.
pub(crate) fn is_text_name(name: &str) -> bool {
    let extension = name.rsplit('.').next().unwrap_or_default();
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "txt"
            | "md"
            | "log"
            | "json"
            | "csv"
            | "tsv"
            | "toml"
            | "yaml"
            | "yml"
            | "ini"
            | "xml"
            | "rs"
            | "c"
            | "cpp"
            | "h"
            | "py"
            | "ps1"
            | "psm1"
            | "psd1"
    )
}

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

#[derive(Clone, Copy)]
struct TextEncoding {
    codec: &'static Encoding,
    bom: usize,
}

impl TextEncoding {
    fn name(self) -> &'static str {
        match (self.codec, self.bom) {
            (encoding, 3) if encoding == UTF_8 => "UTF-8 BOM",
            (encoding, 2) if encoding == UTF_16LE => "UTF-16LE BOM",
            (encoding, 2) if encoding == UTF_16BE => "UTF-16BE BOM",
            (encoding, _) if encoding == GB18030 => "GB18030",
            _ => self.codec.name(),
        }
    }

    fn read(self, bytes: &[u8], complete: bool) -> Option<Cow<'_, str>> {
        let bytes = bytes.get(self.bom..)?;
        // A bounded editor probe may end mid-character. Full decoding always
        // checks every byte and rejects malformed tails.
        let trim = if complete { 0 } else { bytes.len().min(3) };
        for end in (bytes.len() - trim..=bytes.len()).rev() {
            if let Some(text) = self
                .codec
                .decode_without_bom_handling_and_without_replacement(&bytes[..end])
            {
                return text
                    .chars()
                    .all(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t'))
                    .then_some(text);
            }
        }
        None
    }
}

fn supported_guess(encoding: &'static Encoding) -> Option<&'static Encoding> {
    if encoding == GBK {
        Some(GB18030)
    } else if [GB18030, BIG5, SHIFT_JIS, WINDOWS_1252, UTF_8].contains(&encoding) {
        Some(encoding)
    } else {
        None
    }
}

fn declared_xml_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    let prolog = bytes.get(..bytes.len().min(512))?.strip_prefix(b"<?xml")?;
    if !prolog.first()?.is_ascii_whitespace() {
        return None;
    }
    let end = prolog.windows(2).position(|pair| pair == b"?>")?;
    let mut attrs = std::str::from_utf8(&prolog[..end]).ok()?;
    while let Some((key, value)) = attrs.trim_start().split_once('=') {
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let (label, rest) = value[1..].split_once(quote)?;
        if key.trim_end() == "encoding" {
            return supported_guess(Encoding::for_label(label.as_bytes())?);
        }
        attrs = rest;
    }
    None
}

fn choose_encoding(name: &str, bytes: &[u8], complete: bool) -> Option<TextEncoding> {
    if has_binary_header(bytes) {
        return None;
    }
    if let Some((codec, bom)) = Encoding::for_bom(bytes) {
        return Some(TextEncoding { codec, bom });
    }
    let named_text = is_text_name(name);
    let unmarked = |codec| Some(TextEncoding { codec, bom: 0 });
    if bytes.contains(&0) {
        // An unmarked UTF-16 document needs positive byte-order evidence.
        // Requiring ASCII in the implied lane avoids accepting arbitrary NULs.
        if !named_text {
            return None;
        }
        let mut little = 0;
        let mut big = 0;
        for &[first, second] in bytes.as_chunks::<2>().0 {
            let ascii_text =
                |n: u8| n == b' ' || n.is_ascii_graphic() || matches!(n, b'\t' | b'\r' | b'\n');
            little += usize::from(second == 0 && ascii_text(first));
            big += usize::from(first == 0 && ascii_text(second));
        }
        return match (little, big) {
            (2.., 0) => unmarked(UTF_16LE),
            (0, 2..) => unmarked(UTF_16BE),
            _ => None,
        };
    }
    if std::str::from_utf8(bytes).map_or_else(|e| !complete && e.error_len().is_none(), |_| true) {
        return unmarked(UTF_8);
    }
    if named_text && let Some(codec) = declared_xml_encoding(bytes) {
        return unmarked(codec);
    }
    if !named_text || bytes.len() < 4 {
        return None;
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, complete);
    unmarked(supported_guess(detector.guess(None, Utf8Detection::Deny))?)
}

/// Identify an encoding for a verified entry or a bounded prefix of one.
pub fn detect_text_encoding(name: &str, bytes: &[u8], complete: bool) -> Option<&'static str> {
    let encoding = choose_encoding(name, bytes, complete)?;
    encoding.read(bytes, complete)?;
    Some(encoding.name())
}

pub(crate) fn decode_text<'a>(name: &str, bytes: &'a [u8]) -> Option<Cow<'a, str>> {
    choose_encoding(name, bytes, true)?.read(bytes, true)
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
    fn detects_verified_script_and_xml_encodings() {
        let powershell = "# 启动更新\r\nWrite-Output '更新完成'\r\n";
        let little = powershell
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        let big = powershell
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>();
        let (gb, _, failed) = GB18030.encode(powershell);
        assert!(!failed);
        for (bytes, label) in [
            (little.as_slice(), "UTF-16LE"),
            (big.as_slice(), "UTF-16BE"),
            (gb.as_ref(), "GB18030"),
        ] {
            assert_eq!(
                detect_text_encoding("UPDATED.PS1", bytes, true),
                Some(label)
            );
            assert_eq!(
                decode_text("UPDATED.PS1", bytes).as_deref(),
                Some(powershell)
            );
        }
        let xml = "<?xml version='1.0' encoding = 'gb2312'?><a>更新</a>";
        let (bytes, _, failed) = GB18030.encode(xml);
        assert!(!failed);
        assert_eq!(
            detect_text_encoding("PolicyManagement.xml", &bytes, true),
            Some("GB18030")
        );
        assert_eq!(
            decode_text("PolicyManagement.xml", &bytes).as_deref(),
            Some(xml)
        );
        let western = "Résumé des mises à jour. Le fichier est prêt.";
        let (bytes, _, failed) = WINDOWS_1252.encode(western);
        assert!(!failed);
        assert_eq!(decode_text("notes.txt", &bytes).as_deref(), Some(western));
        let json = "{\"title\":\"中文\",\"n\":12,\"n\":345}\r\n";
        let (bytes, _, failed) = GB18030.encode(json);
        assert!(!failed);
        assert_eq!(decode_text("project.json", &bytes).as_deref(), Some(json));
    }

    #[test]
    fn rejects_binary_and_keeps_encoding_hints_strict() {
        for bytes in [
            b"PK\x03\x04data".as_slice(),
            b"binary\0",
            b"\0\0\0\0",
            b"\xff\xfe\xff",
            b"\xef\xbb\xbfscript\xff",
            b"<?xml version='1.0' encoding='utf-8'?><a>\xff</a>",
        ] {
            assert_eq!(detect_text_encoding("sample.ps1", bytes, true), None);
        }
        assert_eq!(detect_text_encoding("custom.ext", b"code\0", true), None);
        assert_eq!(
            detect_text_encoding("sample.ps1", b"script\xe4\xb8", false),
            Some("UTF-8")
        );
        assert_eq!(
            detect_text_encoding("sample.ps1", b"\xef\xbb\xbfscript\xe4\xb8", true),
            None
        );
    }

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
