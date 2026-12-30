use super::*;

fn decode(s: &str, kind: &str, option: i32) -> Value {
    serde_json::from_slice(&document_preview(s.as_bytes(), kind, option)).unwrap()
}

#[test]
fn markdown_blocks_destinations_and_preserves_sections() {
    let result = decode(
        "# 一\n![ok](images/a.png)\n\n## Two\n![bad](../secret.png)\n<img src=\"file:///secret\">\n[link](https://example.org)\n\n|a|b|\n|---|---|\n|1|2|",
        "md",
        0,
    );
    assert_eq!(result["images"], json!(["images/a.png"]));
    let parts = result["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["title"], "一");
    let html = parts[1]["html"].as_str().unwrap();
    assert!(!html.contains("<img src=\"file:"));
    assert!(!html.contains("<a href="));
    assert!(html.contains("<table>"));
    for path in [
        "https://example.org/a",
        "/etc/passwd",
        "..\\a",
        "%2e%2e/b",
        "file:/a",
        "data:x",
        "//server/x",
    ] {
        assert!(!relative(path));
    }
}

#[test]
fn delimited_fields_are_literal() {
    let input = "a;b;c\r\n\"abc;\nxyz\";;=1+2\r\na;b";
    let data = decode(input, "csv", 0);
    assert_eq!(
        data["records"],
        json!([["a", "b", "c"], ["abc;\nxyz", "", "=1+2"], ["a", "b"]])
    );
    assert_eq!(decode("a,b\tc\nd,e\tf", "tsv", 0)["columns"], 2);
    assert_eq!(decode("a|b|c", "csv", 4)["columns"], 3);
    assert_eq!(decode(&"a,b\n".repeat(20001), "csv", 0)["partial"], true);
}

#[test]
fn duplicate_keys_and_xml_names_are_retained() {
    let data = decode(r#"{"k":[1,true],"k":"字"}"#, "json", 0);
    assert_eq!(data["nodes"][3]["path"], r#"$["k"][1]"#);
    assert_eq!(data["nodes"][4]["value"], "字");
    assert_eq!(decode("{\n \"字\": }", "json", 0)["column"], 7);
    assert_eq!(decode("[1,]", "json", 0)["error"], "invalid");
    assert_eq!(decode(&"[".repeat(100), "json", 0)["error"], "limit");
    let xml = decode(
        "<r xmlns:q='urn:test'><q:item n='1'/><q:item>ok</q:item></r>",
        "xml",
        0,
    );
    assert_eq!(xml["nodes"][3]["path"], "/r[1]/{urn:test}item[2]");
    assert!(
        decode(
            "<!DOCTYPE r [<!ENTITY e SYSTEM 'file:///x'>]><r>&e;</r>",
            "xml",
            0
        )
        .get("error")
        .is_some()
    );
    assert_eq!(decode("<a>\n</b>", "xml", 0)["line"], 2);
}

#[test]
fn pdf_page_content_has_no_document_actions() {
    let stream = "BT /F1 18 Tf 20 90 Td (Hello) Tj ET";
    let input = format!(
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (throw 42) >> >> endobj\n2 0 obj << /Type /Pages /Count 2 /Kids [3 0 R 6 0 R] >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 240 120] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >> endobj\n4 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj\n5 0 obj << /Length {} >> stream\n{stream}\nendstream\nendobj\n6 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] >> endobj\ntrailer << /Root 1 0 R /Size 7 >>\n%%EOF",
        stream.len()
    );
    let metadata = decode(&input, "pdf", -2);
    assert!(metadata["pages"][0].get("text").is_none());
    let data = decode(&input, "pdf", -1);
    assert_eq!(data["pages"][0]["text"], "Hello", "{data}");
    assert_eq!(data["pages"][1]["text"], "");
    let image = document_preview(input.as_bytes(), "pdf", 0);
    assert!(image.starts_with(b"RGBA"));
    assert!(image[8..].contains(&0));
    assert_eq!(decode("not a PDF", "pdf", -1)["error"], "invalid");
    assert_eq!(decode(&input, "pdf", 7)["error"], "invalid");
}
