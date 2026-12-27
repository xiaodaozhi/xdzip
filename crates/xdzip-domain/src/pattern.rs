//! Bounded, case-sensitive creation rules and the wildcard primitive shared with search.

/// Only the latest star can need advancing. This avoids recursive branching both
/// across path components and within an individual Unicode name.
fn wildcard<P, N>(
    mut pattern: P,
    mut name: N,
    star: P::Item,
    matches: impl Fn(P::Item, N::Item) -> bool,
) -> bool
where
    P: Iterator + Clone,
    N: Iterator + Clone,
    P::Item: PartialEq + Copy,
{
    let mut restart: Option<(P, N)> = None;
    loop {
        let Some(c) = name.clone().next() else {
            return pattern.all(|p| p == star);
        };
        match pattern.next() {
            Some(p) if p == star => restart = Some((pattern.clone(), name.clone())),
            Some(p) if matches(p, c) => {
                name.next();
            }
            _ => {
                let Some((suffix, old)) = &mut restart else {
                    return false;
                };
                if old.next().is_none() {
                    return false;
                }
                pattern = suffix.clone();
                name = old.clone();
            }
        }
    }
}

/// Match the complete text. Each question mark consumes one Unicode scalar.
pub fn glob(pattern: &str, text: &str) -> bool {
    wildcard(pattern.chars(), text.chars(), '*', |p, c| {
        p == '?' || p == c
    })
}

/// Explicit archive-relative globs. An empty list preserves the normal input policy.
#[derive(Clone, Debug, Default)]
pub struct Exclusions {
    patterns: Vec<String>,
    /// Optional project rule filename, resolved under the selected directories.
    pub project: String,
    /// Explicit omissions from a reviewed list, matched literally.
    pub omitted: std::collections::BTreeSet<String>,
    /// Expected scan fingerprint when creating from a reviewed list.
    pub expected: String,
    /// Retain explanations and return empty trees during preview only.
    pub review: bool,
}

impl Exclusions {
    /// Validate once before enqueueing. No absolute paths, parent traversal or
    /// empty components. Only a complete component can be a recursive wildcard.
    pub fn parse<'a>(patterns: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        let mut rules = Vec::new();
        let mut bytes = 0;
        for raw in patterns {
            let rule = raw.trim();
            bytes += raw.len();
            if rules.len() >= 64
                || bytes > 4096
                || rule.len() > 256
                || rule.contains(['\\', ':'])
                || rule.chars().any(char::is_control)
                || rule
                    .strip_suffix('/')
                    .unwrap_or(rule)
                    .split('/')
                    .any(|part| {
                        matches!(part, "" | "." | "..") || (part != "**" && part.contains("**"))
                    })
            {
                return None;
            }
            rules.push(rule.to_owned());
        }
        Some(Self {
            patterns: rules,
            ..Self::default()
        })
    }

    /// Whether no additional filtering is requested.
    pub fn is_empty(&self) -> bool {
        self.patterns.is_empty() && self.omitted.is_empty() && self.project.is_empty()
    }

    /// Heap storage charged against the task queue.
    pub fn retained_bytes(&self) -> usize {
        self.project.capacity()
            + self.expected.capacity()
            + self
                .omitted
                .iter()
                .map(|s| s.capacity() + 64)
                .sum::<usize>()
            + self.patterns.capacity() * std::mem::size_of::<String>()
            + self.patterns.iter().map(String::capacity).sum::<usize>()
    }

    /// Accept slash-separated member names, including the selected root.
    pub fn matches(&self, path: &str, directory: bool) -> bool {
        self.reason(path, directory).is_some()
    }
    /// Identify a manual or exact exclusion before project rules.
    pub fn reason(&self, path: &str, directory: bool) -> Option<&str> {
        if self.omitted.contains(path) {
            return Some("");
        }
        let leaf = path.rsplit('/').next().unwrap_or(path);
        self.patterns
            .iter()
            .find(|rule| {
                let pattern = match rule.strip_suffix('/') {
                    Some(_) if !directory => return false,
                    Some(p) => p,
                    None => rule.as_str(),
                };
                if pattern.contains('/') {
                    wildcard(pattern.split('/'), path.split('/'), "**", glob)
                } else {
                    glob(pattern, leaf)
                }
            })
            .map(String::as_str)
    }
}

/// Directory-local subset of gitignore. Descendants of excluded folders
/// are never opened. A leading slash anchors an otherwise bare filename.
#[derive(Default)]
pub struct ProjectRules(Vec<(String, bool, bool, bool, usize)>);
impl ProjectRules {
    /// The host limits total file bytes. Reject unsupported syntax explicitly.
    pub fn parse(text: &str) -> Option<Self> {
        let mut rules = Vec::new();
        for (line, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let raw = raw.trim_end_matches(' ');
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let neg = raw.starts_with('!');
            let raw = raw.strip_prefix('!').unwrap_or(raw);
            let dir = raw.ends_with('/');
            let raw = raw.strip_suffix('/').unwrap_or(raw);
            let anchored = raw.contains('/');
            let raw = raw.strip_prefix('/').unwrap_or(raw);
            let mut pattern = String::new();
            let mut chars = raw.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next()? {
                        '*' => pattern.push('\u{1}'),
                        '?' => pattern.push('\u{2}'),
                        v @ ('#' | '!' | ' ' | '[' | ']' | '\\') => pattern.push(v),
                        _ => return None,
                    },
                    '[' | ']' => return None,
                    v if v.is_control() => return None,
                    v => pattern.push(v),
                }
            }
            if rules.len() >= 512
                || pattern.len() > 512
                || pattern
                    .split('/')
                    .any(|s| matches!(s, "" | "." | "..") || (s != "**" && s.contains("**")))
            {
                return None;
            }
            rules.push((pattern, neg, dir, anchored, line + 1));
        }
        Some(Self(rules))
    }
    /// Last matching rule wins. The line number is sufficient for the UI.
    pub fn decision(&self, path: &str, directory: bool) -> Option<(bool, usize)> {
        let cmp = |p: &str, t: &str| {
            wildcard(p.chars(), t.chars(), '*', |a, b| match a {
                '?' => true,
                '\u{1}' => b == '*',
                '\u{2}' => b == '?',
                _ => a == b,
            })
        };
        for (pat, neg, dir, anchor, line) in self.0.iter().rev() {
            if *dir && !directory {
                continue;
            }
            let hit = if *anchor {
                !(pat.ends_with("/**") && pat.trim_end_matches("/**") == path)
                    && wildcard(pat.split('/'), path.split('/'), "**", cmp)
            } else {
                cmp(pat, path.rsplit('/').next().unwrap_or(path))
            };
            if hit {
                return Some((!*neg, *line));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_rules_are_bounded_and_relative() {
        for rule in [
            "", " ", "/abs", "../bad", "x/./y", "x//y", "a**b", "C:/x", "a\\b", "a\0b",
        ] {
            assert!(Exclusions::parse([rule]).is_none());
        }
        assert!(Exclusions::parse(std::iter::repeat_n("a", 65)).is_none());
        assert!(Exclusions::parse(["a".repeat(257).as_str()]).is_none());
        assert!(Exclusions::parse(std::iter::repeat_n("x".repeat(256).as_str(), 17)).is_none());
    }

    #[test]
    fn globs_distinguish_names_components_and_directories() {
        let rules =
            Exclusions::parse(["*.tmp", "cache/", "src/**/中?.txt", "a/*/b", "**/build/*.o"])
                .unwrap();
        for file in [
            "x.tmp",
            "a/b/test.tmp",
            "src/中文.txt",
            "src/x/y/中巴.txt",
            "a/1/b",
            "build/a.o",
            "pkg/build/b.o",
        ] {
            assert!(rules.matches(file, false), "{file}");
        }
        assert!(rules.matches("a/cache", true));
        for file in [
            "x.TMP",
            "cache",
            "a/cache",
            "x/src/中文.txt",
            "src/中.txt",
            "a/1/2/b",
            "build/a/b.o",
        ] {
            assert!(!rules.matches(file, false), "{file}");
        }
    }
}
