use super::*;
use xdzip_domain::path::PortablePath;

fn csv(s: &str) -> String {
    let prefix =
        if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']) {
            "'"
        } else {
            ""
        };
    format!("\"{prefix}{}\"", s.replace('"', "\"\""))
}
fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn render(rows: &[Value], opt: &Value, control: &Cancellation) -> Result<String> {
    let format = text(&opt["format"]);
    let mut fields = vec!["path"];
    if opt["source"] != false {
        fields.extend(["source", "layers", "id"])
    }
    if opt["size"] != false {
        fields.push("size")
    }
    if !text(&opt["needle"]).is_empty() {
        fields.extend(["line", "excerpt"])
    }
    if opt["digest"] == true {
        fields.push("sha256")
    }
    let line = |cells: &[&str]| -> String {
        match format {
            "csv" => cells.iter().map(|s| csv(s)).collect::<Vec<_>>().join(",") + "\r\n",
            "html" => format!(
                "<tr><td>{}</td></tr>\n",
                cells
                    .iter()
                    .map(|s| html(s))
                    .collect::<Vec<_>>()
                    .join("</td><td>")
            ),
            _ => {
                cells
                    .iter()
                    .map(|s| {
                        s.replace('\\', "\\\\")
                            .replace('\t', "\\t")
                            .replace('\n', "\\n")
                            .replace('\r', "\\r")
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
                    + "\n"
            }
        }
    };
    let mut out = match format {
        "json" => "[".to_owned(),
        "html" => {
            String::from("<!doctype html><meta charset=\"utf-8\"><title>XDZip</title><table>")
                + &line(&fields)
        }
        "csv" | "txt" => line(&fields),
        _ => return Err("invalid_options"),
    };
    for (i, row) in rows.iter().enumerate() {
        check(control)?;
        let mut values = vec![];
        for field in &fields {
            values.push(match *field {
                "layers" => Value::String(
                    row["place"]["layers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|v| text(&v["name"]))
                        .collect::<Vec<_>>()
                        .join(" / "),
                ),
                "source" => row["place"]["source"].clone(),
                "sha256" => row["digest"].clone(),
                "line" | "excerpt" => row["hit"][field].clone(),
                "path" if opt["flat"] == true => Value::String(
                    text(&row["path"])
                        .trim_end_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                ),
                _ => row[field].clone(),
            });
        }
        if format == "json" {
            if i > 0 {
                out.push(',')
            }
            let map: serde_json::Map<String, Value> = fields
                .iter()
                .zip(values)
                .map(|(k, v)| (k.to_string(), v))
                .collect();
            out.push_str(&Value::Object(map).to_string());
        } else {
            let cells: Vec<_> = values
                .iter()
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    Value::Null => "N/A".to_owned(),
                    _ => v.to_string(),
                })
                .collect();
            out.push_str(&line(&cells.iter().map(String::as_str).collect::<Vec<_>>()));
        }
        if out.len() > 64 << 20 {
            return Err("resource_limit");
        }
    }
    if format == "json" {
        out.push(']')
    }
    if format == "html" {
        out.push_str("</table>")
    }
    Ok(out)
}
pub(super) fn save(rows: &[Value], opt: &Value, path: &Path, control: &Cancellation) -> Result<()> {
    let leaf = path
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(PortablePath::parse)
        .ok_or("unsafe_name")?;
    let grant = Grant::for_selected_creation(path.parent().ok_or("unsafe_target")?)
        .map_err(OutputError::code)?;
    if grant.existing(&leaf).map_err(OutputError::code)?.is_some() {
        return Err("output_conflict");
    }
    let data = render(rows, opt, control)?;
    crate::hashing::manifest::publish(grant, leaf, data.as_bytes(), control)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_and_publish_exclusively() {
        let rows = [
            json!({"id":"2","path":" =<script>\"","size":null}),
            json!({"id":"3","path":"a/\t中文","size":"0"}),
        ];
        let control = Cancellation::default();
        let csv = render(&rows, &json!({"format":"csv"}), &control).unwrap();
        assert!(csv.contains("\"' =<script>\"\"\""));
        let html = render(&rows, &json!({"format":"html"}), &control).unwrap();
        assert!(html.contains("&lt;script&gt;&quot;"));
        assert!(!html.contains("<script>"));
        let txt = render(&rows, &json!({"format":"txt","flat":true}), &control).unwrap();
        assert!(txt.contains("\\t中文"));
        let options = json!({"format":"json","digest":true});
        let file = StreamDirectory::new().unwrap();
        let dest = file.path().unwrap().join("rows.json");
        save(&rows, &options, &dest, &control).unwrap();
        let guard = file.take_output("rows.json").unwrap();
        let bytes = fs::read(&dest).unwrap();
        let result: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(result[0]["size"].is_null());
        assert!(result[1]["sha256"].is_null());
        assert_eq!(result[1]["size"], "0");
        assert!(save(&rows, &options, &dest, &control).is_err());
        assert_eq!(fs::read(&dest).unwrap(), bytes);
        control.cancel();
        let other = dest.with_extension("other");
        assert_eq!(save(&rows, &options, &other, &control), Err("cancelled"));
        assert!(!other.exists());
        drop(guard);
    }
}
