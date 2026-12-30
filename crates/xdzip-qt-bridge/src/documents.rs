//! In-memory preview conversions. Only the document subprocess invokes these.
mod pdf;
#[cfg(test)]
mod tests;
mod tree;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use serde_json::{Value, json};

pub(crate) fn document_preview(bytes: &[u8], kind: &str, option: i32) -> Vec<u8> {
    let result = if kind == "pdf" {
        pdf::preview(bytes, option)
    } else {
        std::str::from_utf8(bytes)
            .map_err(|_| "invalid")
            .and_then(|s| {
                if s.len() > 4 * 1024 * 1024 {
                    return Err("limit");
                }
                let value = match kind {
                    "csv" | "tsv" => table(s, kind, option)?,
                    "json" | "xml" => tree::parse(s, kind),
                    "md" | "markdown" => markdown(s)?,
                    _ => return Err("invalid"),
                };
                serde_json::to_vec(&value).map_err(|_| "invalid")
            })
    };
    match result {
        Ok(out) if out.len() <= 24 * 1024 * 1024 => out,
        other => json!({"error":other.err().unwrap_or("limit")})
            .to_string()
            .into_bytes(),
    }
}

fn table(s: &str, kind: &str, option: i32) -> Result<Value, &'static str> {
    let choices = *b",\t;|";
    let reader = |sep| {
        csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(sep)
            .from_reader(s.as_bytes())
    };
    let sep = if option == 0 {
        let mut best = if kind == "tsv" { b'\t' } else { b',' };
        let mut score = 0;
        for sep in [best, b',', b'\t', b';', b'|'] {
            let counts: Vec<_> = reader(sep)
                .records()
                .take(12)
                .flatten()
                .map(|r| r.len())
                .collect();
            let n = counts.iter().filter(|&&n| n > 1).count();
            if n > score {
                best = sep;
                score = n;
            }
        }
        best
    } else {
        *choices.get((option - 1) as usize).ok_or("invalid")?
    };
    let mut records = Vec::new();
    let mut columns = 0;
    let mut partial = false;
    for record in reader(sep).records() {
        let row = record.map_err(|_| "invalid")?;
        columns = columns.max(row.len());
        if columns > 256 {
            return Err("limit");
        }
        if records.len() >= 20000 || (records.len() + 1) * columns > 200000 {
            partial = true;
            break;
        }
        records.push(row.iter().map(str::to_owned).collect::<Vec<_>>());
    }
    Ok(json!({"records":records,"columns":columns,"partial":partial,"delimiter":sep}))
}

fn relative(s: &str) -> bool {
    s.len() <= 512
        && !s.contains([':', '\\', '?', '#', '%'])
        && !s.chars().any(char::is_control)
        && s.split('/').all(|p| !p.is_empty() && p != ".." && p != ".")
}

fn markdown(s: &str) -> Result<Value, &'static str> {
    if s.len() > 1024 * 1024 {
        return Err("limit");
    }
    let mut parts = vec![];
    let mut images = vec![];
    let mut events = vec![];
    let mut heading = false;
    let mut title = String::new();
    let mut depth = 0;
    let mut image_depth = 0;
    let mut start = 0;
    let mut count = 0;
    let flush = |events: &mut Vec<_>, parts: &mut Vec<_>, title: &mut String, start| {
        if !events.is_empty() {
            let mut body = String::new();
            html::push_html(&mut body, events.drain(..));
            parts.push(json!({"title":title,"html":body,"offset":start}));
            title.clear();
        }
    };
    for (event, range) in Parser::new_ext(s, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH)
        .into_offset_iter()
    {
        count += 1;
        if count > 40000 || parts.len() > 512 || depth > 64 {
            return Err("limit");
        }
        if image_depth > 0 {
            match event {
                Event::Start(_) => image_depth += 1,
                Event::End(_) => image_depth -= 1,
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                image_depth = 1;
                let dest = dest_url.strip_prefix("./").unwrap_or(&dest_url);
                if images.len() < 8 && relative(dest) {
                    let n = images.len();
                    images.push(dest.to_owned());
                    events.push(Event::Html(format!("<img src=\"xdzip:{n}\">").into()));
                } else {
                    events.push(Event::Html("<img src=\"xdzip:missing\">".into()));
                }
                continue;
            }
            // Drop all destinations. Raw HTML is escaped as literal source.
            Event::Start(Tag::Link { .. }) | Event::End(TagEnd::Link) => continue,
            Event::Html(raw) | Event::InlineHtml(raw) => {
                events.push(Event::Text(raw));
                continue;
            }
            Event::Start(ref tag) => {
                if depth == 0 && matches!(tag, Tag::Heading { .. }) {
                    flush(&mut events, &mut parts, &mut title, start);
                    start = range.start;
                    heading = true;
                }
                depth += 1;
            }
            Event::End(end) => {
                depth -= 1;
                if matches!(end, TagEnd::Heading(_)) {
                    heading = false;
                }
            }
            Event::Text(ref t) | Event::Code(ref t) if heading => title.push_str(t),
            _ => {}
        }
        events.push(event);
    }
    flush(&mut events, &mut parts, &mut title, start);
    Ok(json!({"parts":parts,"images":images}))
}
