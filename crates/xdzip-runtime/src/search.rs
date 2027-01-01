//! Metadata-only matching shared by in-memory and borrowed disk records.
use std::borrow::Cow;
use xdzip_codec_api::{Entry, ScanError, time::Calendar};
use xdzip_domain::pattern::glob;

pub(crate) struct Metadata<'a> {
    pub name: &'a str,
    pub directory: bool,
    pub size: Option<u64>,
    pub date: u32,
    pub method: u16,
    pub encrypted: bool,
    pub warning: bool,
}

impl<'a> From<&'a Entry> for Metadata<'a> {
    fn from(e: &'a Entry) -> Self {
        Self {
            name: &e.display_name,
            directory: e.directory,
            size: e.size_known.then_some(e.size),
            date: e.modified_dos,
            method: e.details.effective_method.unwrap_or(e.method),
            encrypted: e.encrypted,
            warning: e.warning,
        }
    }
}

enum Term {
    Contains(String),
    Glob(String),
    Extensions(Vec<String>),
    Size(u64, u64),
    Date(u64, u64),
    Method(u16),
    Encrypted(bool),
    Warning(bool),
    Directory(bool),
}

pub(crate) struct Search(Vec<(bool, Term)>);

fn bytes(value: &str) -> Option<u64> {
    let end = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    let factor = match &value[end..] {
        "" | "b" => 1,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        _ => return None,
    };
    value[..end].parse::<u64>().ok()?.checked_mul(factor)
}

fn date(value: &str) -> Option<u64> {
    if value.len() != 10 || !value.is_ascii() || &value[4..5] != "-" || &value[7..8] != "-" {
        return None;
    }
    let day = Calendar {
        year: value[..4].parse().ok()?,
        month: value[5..7].parse().ok()?,
        day: value[8..].parse().ok()?,
        hour: 0,
        minute: 0,
        second: 0,
    };
    if !(1980..=2107).contains(&day.year) {
        return None;
    }
    Some(u64::from(day.wrapping_dos()? >> 16))
}

fn range(value: &str, parse: fn(&str) -> Option<u64>) -> Option<(u64, u64)> {
    if let Some((start, end)) = value.split_once("..") {
        let (lo, hi) = (parse(start)?, parse(end)?);
        return (lo <= hi).then_some((lo, hi));
    }
    let number = parse(value.trim_start_matches(['<', '>', '=']))?;
    match &value[..value.len() - value.trim_start_matches(['<', '>', '=']).len()] {
        ">" => Some((number.checked_add(1)?, u64::MAX)),
        ">=" => Some((number, u64::MAX)),
        "<" => Some((0, number.checked_sub(1)?)),
        "<=" => Some((0, number)),
        "" | "=" => Some((number, number)),
        _ => None,
    }
}

fn boolean(value: &str) -> Option<bool> {
    match value {
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

fn term(token: &str) -> Option<Term> {
    let (field, value) = token.split_once(':').unwrap_or(("", token));
    Some(match field {
        "ext" => {
            let suffixes = value
                .split(',')
                .map(|s| s.trim_start_matches('.').to_owned())
                .collect::<Vec<_>>();
            if suffixes.iter().any(|s| s.is_empty() || s.contains('/')) {
                return None;
            }
            Term::Extensions(suffixes)
        }
        "size" => {
            let (a, b) = range(value, bytes)?;
            Term::Size(a, b)
        }
        "date" => {
            let (a, b) = range(value, date)?;
            Term::Date(a, b)
        }
        "encrypted" => Term::Encrypted(boolean(value)?),
        "warning" => Term::Warning(boolean(value)?),
        "method" => Term::Method(if value == "store" {
            0
        } else {
            value.parse().ok()?
        }),
        "type" => Term::Directory(match value {
            "file" => false,
            "dir" => true,
            _ => return None,
        }),
        _ if token.contains(['*', '?']) => Term::Glob(token.into()),
        _ => Term::Contains(token.into()),
    })
}

/// Validate with the actual query parser and expose original UTF-16 ranges for Qt.
pub fn search_conditions(text: &str) -> String {
    let mut ranges = Vec::new();
    if Search::parse_with(text, |from, to| {
        let start = text[..from].encode_utf16().count();
        ranges.push([start, start + text[from..to].encode_utf16().count()]);
    })
    .is_err()
    {
        return String::new();
    }
    serde_json::json!({"ranges":ranges}).to_string()
}

impl Search {
    pub(crate) fn parse(text: &str) -> Result<Self, ScanError> {
        Self::parse_with(text, |_, _| {})
    }
    fn parse_with(text: &str, mut span: impl FnMut(usize, usize)) -> Result<Self, ScanError> {
        if text.len() > 1024 {
            return Err(ScanError::Limit);
        }
        let folded = text.to_lowercase();
        if let Some(literal) = folded.strip_prefix("literal:") {
            return Ok(Self(vec![(false, Term::Contains(literal.into()))]));
        }
        // Preserve ordinary multi-word substring searches, including spaces.
        let advanced = folded.split_whitespace().any(|t| {
            t.starts_with('-')
                || t.contains(['*', '?', '"'])
                || matches!(
                    t.split_once(':').map(|p| p.0),
                    Some("ext" | "size" | "date" | "encrypted" | "warning" | "method" | "type")
                )
        });
        if !advanced {
            return Ok(Self(vec![(false, Term::Contains(folded))]));
        }
        let mut terms = Vec::new();
        let mut quoted = false;
        let mut token = String::new();
        let mut start = None;
        for (pos, ch) in text.char_indices().chain([(text.len(), ' ')]) {
            if !ch.is_whitespace() {
                start.get_or_insert(pos);
            }
            if ch == '"' {
                quoted = !quoted;
            } else if !quoted && ch.is_whitespace() {
                let from = start.take().unwrap_or(pos);
                if token.is_empty() {
                    continue;
                }
                if terms.len() >= 32 {
                    return Err(ScanError::Limit);
                }
                span(from, pos);
                let excluded = token.starts_with('-') && token.len() > 1;
                terms.push((
                    excluded,
                    term(&token[usize::from(excluded)..].to_lowercase())
                        .ok_or(ScanError::Invalid)?,
                ));
                token.clear();
            } else {
                token.push(ch);
            }
        }
        if quoted || terms.is_empty() {
            return Err(ScanError::Invalid);
        }
        Ok(Self(terms))
    }

    pub(crate) fn matches(&self, entry: Metadata<'_>) -> bool {
        let name = if entry
            .name
            .bytes()
            .all(|b| b.is_ascii() && !b.is_ascii_uppercase())
        {
            Cow::Borrowed(entry.name)
        } else {
            Cow::Owned(entry.name.to_lowercase())
        };
        let path = name.trim_end_matches('/');
        let base = path.rsplit('/').next().unwrap_or(path);
        self.0.iter().all(|(excluded, t)| {
            let hit = match t {
                Term::Contains(s) => name.contains(s),
                Term::Glob(s) => glob(s, if s.contains('/') { &name } else { base }),
                Term::Extensions(ext) => {
                    !entry.directory
                        && ext
                            .iter()
                            .any(|s| base.strip_suffix(s).is_some_and(|p| p.ends_with('.')))
                }
                Term::Size(lo, hi) => {
                    !entry.directory && entry.size.is_some_and(|n| (*lo..=*hi).contains(&n))
                }
                Term::Date(lo, hi) => {
                    entry.date != 0 && (*lo..=*hi).contains(&u64::from(entry.date >> 16))
                }
                Term::Encrypted(value) => entry.encrypted == *value,
                Term::Warning(value) => entry.warning == *value,
                Term::Method(value) => !entry.directory && entry.method == *value,
                Term::Directory(value) => entry.directory == *value,
            };
            hit != *excluded
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry() -> Metadata<'static> {
        Metadata {
            name: "docs/报告 May.ZIP",
            directory: false,
            size: Some(1024),
            date: (date("2024-02-29").unwrap() as u32) << 16,
            method: 0,
            encrypted: true,
            warning: true,
        }
    }
    #[test]
    fn condition_ranges_preserve_original_text() {
        assert_eq!(
            search_conditions("🦀  -\"A B\" EXT:PNG"),
            r#"{"ranges":[[0,2],[4,10],[11,18]]}"#
        );
        assert_eq!(search_conditions("literal:ext:abc"), r#"{"ranges":[]}"#);
        assert_eq!(search_conditions("\"A B\""), r#"{"ranges":[[0,5]]}"#);
        assert!(search_conditions("size:bad").is_empty());
        assert!(search_conditions("type:file \"a").is_empty());
    }
    #[test]
    fn metadata_filters_are_conjunctive_and_case_insensitive() {
        for s in [
            "报告 May",
            "报?* ext:tar.gz,zip size:1KiB..2M -ext:txt",
            "docs/* date:2024-02-29 encrypted:yes method:store warning:true",
            r#""报告 May" -draft date:>=2024-02-28"#,
            "type:file size:>0 size:<=1K",
        ] {
            assert!(Search::parse(s).unwrap().matches(entry()), "{s}");
        }
        for s in [
            "-*.zip",
            "ext:ip",
            "warning:no",
            "date:<2024-02-29",
            "encrypted:false",
            "type:dir",
            "size:>1k",
            "-docs/*",
        ] {
            assert!(!Search::parse(s).unwrap().matches(entry()), "{s}");
        }
        for s in [
            "size:2..1",
            "size:10tb",
            "date:2023-02-29",
            "warning:maybe",
            "ext:,txt",
            "size:18446744073709551615G",
        ] {
            assert!(Search::parse(s).is_err(), "{s}");
        }
        assert!(!Search::parse("size:0").unwrap().matches(Metadata {
            size: None,
            ..entry()
        }));
        assert!(
            !Search::parse("date:<2025-01-01")
                .unwrap()
                .matches(Metadata { date: 0, ..entry() })
        );
    }
}
