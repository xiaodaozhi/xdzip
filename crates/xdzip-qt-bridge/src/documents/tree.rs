//! Preserve order, duplicate keys and source coordinates. The source is never serialized back.
use serde_json::{Value, json};

struct Tree<'a> {
    source: &'a str,
    at: usize,
    nodes: Vec<Value>,
    path_bytes: usize,
}
type Check = Result<(), &'static str>;

impl Tree<'_> {
    fn add(&mut self, depth: usize, name: &str, value: &str, path: &str, offset: usize) -> Check {
        self.path_bytes += path.len();
        if depth > 64
            || self.nodes.len() >= 20000
            || self.path_bytes > 2_000_000
            || path.len() > 4096
        {
            return Err("limit");
        }
        self.nodes
            .push(json!({"depth":depth,"name":name,"value":value,"path":path,"offset":offset}));
        Ok(())
    }
    fn peek(&mut self) -> Option<u8> {
        while matches!(
            self.source.as_bytes().get(self.at),
            Some(b' ' | b'\n' | b'\t' | b'\r')
        ) {
            self.at += 1;
        }
        self.source.as_bytes().get(self.at).copied()
    }
    fn string(&mut self) -> Result<String, &'static str> {
        if self.peek() != Some(b'"') {
            return Err("invalid");
        }
        let mut stream =
            serde_json::Deserializer::from_str(&self.source[self.at..]).into_iter::<String>();
        let value = stream.next().ok_or("invalid")?.map_err(|e| {
            self.at += e.column().saturating_sub(1);
            "invalid"
        })?;
        self.at += stream.byte_offset();
        Ok(value)
    }
    fn json(&mut self, depth: usize, name: &str, path: &str) -> Check {
        let ch = self.peek().ok_or("invalid")?;
        let start = self.at;
        if ch != b'[' && ch != b'{' {
            let value = if ch == b'"' {
                self.string()?
            } else {
                let mut stream =
                    serde_json::Deserializer::from_str(&self.source[start..]).into_iter::<Value>();
                stream.next().ok_or("invalid")?.map_err(|_| "invalid")?;
                self.at += stream.byte_offset();
                self.source[start..self.at].to_owned()
            };
            return self.add(depth, name, &value, path, start);
        }
        let array = ch == b'[';
        let end = if array { b']' } else { b'}' };
        self.add(depth, name, if array { "[ ]" } else { "{ }" }, path, start)?;
        self.at += 1;
        if self.peek() != Some(end) {
            let mut idx = 0;
            loop {
                let key = if array {
                    idx.to_string()
                } else {
                    let k = self.string()?;
                    if self.peek() != Some(b':') {
                        return Err("invalid");
                    }
                    self.at += 1;
                    k
                };
                let child = if array {
                    format!("{path}[{idx}]")
                } else {
                    format!("{path}[{}]", json!(key))
                };
                self.json(depth + 1, &key, &child)?;
                idx += 1;
                if self.peek() != Some(b',') {
                    break;
                }
                self.at += 1;
            }
        }
        if self.peek() != Some(end) {
            return Err("invalid");
        }
        self.at += 1;
        Ok(())
    }
    fn xml(&mut self) -> Check {
        let doc = roxmltree::Document::parse_with_options(
            self.source,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: 20001,
                ..Default::default()
            },
        )
        .map_err(|e| {
            let pos = e.pos();
            self.at = self
                .source
                .split_inclusive('\n')
                .take(pos.row.saturating_sub(1) as usize)
                .map(str::len)
                .sum();
            self.at += self.source[self.at..]
                .chars()
                .take(pos.col.saturating_sub(1) as usize)
                .map(char::len_utf8)
                .sum::<usize>();
            if matches!(e, roxmltree::Error::NodesLimitReached) {
                "limit"
            } else {
                "invalid"
            }
        })?;
        let mut parents = vec![String::new()];
        let mut counts = std::collections::HashMap::new();
        for node in doc.descendants().filter(|n| n.is_element() || n.is_text()) {
            let depth = node.ancestors().take(67).count() - 2;
            if depth > 64 {
                return Err("limit");
            }
            parents.truncate(depth + 1);
            let tag = node.tag_name();
            let name = if node.is_text() {
                "text()".to_owned()
            } else if let Some(ns) = tag.namespace() {
                format!("{{{ns}}}{}", tag.name())
            } else {
                tag.name().to_owned()
            };
            let n = counts
                .entry((node.parent().map(|p| p.id()), name.clone()))
                .or_insert(0);
            *n += 1;
            let path = format!("{}/{}[{}]", parents[depth], name, n);
            let text = if node.is_text() {
                node.text().unwrap_or_default()
            } else {
                ""
            };
            if node.is_text() && text.trim().is_empty() {
                continue;
            }
            self.add(depth, &name, text, &path, node.range().start)?;
            for attr in node.attributes() {
                let key = match attr.namespace() {
                    Some(ns) => format!("@{{{ns}}}{}", attr.name()),
                    None => format!("@{}", attr.name()),
                };
                self.add(
                    depth + 1,
                    &key,
                    attr.value(),
                    &format!("{path}/{key}"),
                    attr.range().start,
                )?;
            }
            parents.push(path);
        }
        Ok(())
    }
}

pub(super) fn parse(source: &str, kind: &str) -> Value {
    let mut tree = Tree {
        source,
        at: 0,
        nodes: vec![],
        path_bytes: 0,
    };
    let result = if kind == "xml" {
        tree.xml()
    } else {
        tree.json(0, "$", "$").and_then(|_| {
            if tree.peek().is_none() {
                Ok(())
            } else {
                Err("invalid")
            }
        })
    };
    if let Err(error) = result {
        let at = source.floor_char_boundary(tree.at.min(source.len()));
        let pre = &source[..at];
        return json!({"error":error,"offset":at,"line":pre.lines().count()+usize::from(pre.is_empty()||pre.ends_with('\n')),
                      "column":pre.rsplit('\n').next().unwrap_or_default().chars().count()+1});
    }
    json!({"nodes":tree.nodes})
}
