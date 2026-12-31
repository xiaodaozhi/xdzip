//! CLI projections of the same bounded reports used by the desktop.
use crate::{
    absolute,
    output::{Failure, Response, Result},
    path_text, pipeline,
    runtime::Runtime,
};
use clap::ArgMatches;
use serde_json::{Value, json};
use std::fmt::Write;
use xdzip_runtime::{
    discovery,
    service::{Command, Payload},
};

pub fn supports(name: &str) -> bool {
    matches!(
        name,
        "find" | "search" | "duplicates" | "sync" | "analyze" | "diff"
    )
}

// A final envelope preserves counters, warnings, fingerprints and the exit code,
// including for empty results. Each array can be reconstructed by its field name.
pub fn emit_lines(mut response: Response) -> Result<i32> {
    for (field, values) in response
        .data
        .as_object_mut()
        .ok_or("invalid_runtime_reply")?
    {
        if let Some(rows) = values.as_array_mut() {
            for row in rows.drain(..) {
                if crate::terminal::interrupted() {
                    return Err("cancelled".into());
                }
                pipeline::write_line(&json!({"command":response.command,"type":field,"data":row}))?;
            }
        }
    }
    #[derive(serde::Serialize)]
    struct Summary {
        r#type: &'static str,
        exit_code: i32,
        #[serde(flatten)]
        response: Response,
    }
    let exit_code = response.exit;
    pipeline::write_line(&Summary {
        r#type: "summary",
        exit_code,
        response,
    })?;
    Ok(exit_code)
}

fn array<'a>(data: &'a Value, key: &str) -> Result<&'a [Value]> {
    Ok(data[key].as_array().ok_or("invalid_runtime_reply")?)
}
fn arg<'a>(args: &'a ArgMatches, key: &str) -> Result<&'a str> {
    Ok(args.get_one::<String>(key).ok_or("invalid_arguments")?)
}
fn incomplete(response: &mut Response, code: &str) {
    response.warnings.push(code.into());
    response.exit = 1;
    response.status = "partial".into();
    response.error_code = code.into();
}

pub fn search(runtime: &mut Runtime, args: &ArgMatches, source: &str) -> Result<Response> {
    let needle = arg(args, "needle")?;
    let filter = arg(args, "filter")?;
    if needle.is_empty()
        || needle.len() > 1024
        || needle.contains(['\r', '\n'])
        || filter.len() > 1024
    {
        return Err(Failure::usage("invalid_search"));
    }
    let folder = arg(args, "in")?.trim_end_matches('/');
    let prefix = if folder.is_empty() {
        String::new()
    } else {
        runtime.select(vec![], vec![], folder.to_owned())?;
        format!("{folder}/")
    };
    let options = json!({
        "scope":"current","prefix":prefix,"needle":needle,"filter":filter,
        "depth":args.get_one::<u8>("depth"),
        "place":{"source":source,"layers":[]},
        "suffixes":xdzip_codec_api::registry::drop_suffixes()
    });
    let request = discovery::Request {
        session: runtime.session,
        options: options.to_string(),
        selectors: vec![],
        output: String::new(),
    };
    let Some(Payload::Discovery(bytes)) = runtime.call(Command::Discover(request))?.pop() else {
        return Err("invalid_runtime_reply".into());
    };
    let data: Value = serde_json::from_slice(&bytes)?;
    let mut text = String::new();
    for row in array(&data, "rows")? {
        for layer in array(&row["place"], "layers")? {
            let _ = write!(text, "{} / ", layer["name"]);
        }
        let hit = &row["hit"];
        let column = hit["column"].as_u64().ok_or("invalid_runtime_reply")? + 1;
        let _ = writeln!(
            text,
            "{}:{}:{column}  {}",
            row["path"], hit["line"], hit["excerpt"]
        );
    }
    let issues = array(&data, "issues")?;
    for issue in issues {
        let _ = writeln!(text, "{}  {}", issue["name"], issue["reason"]);
    }
    let limited = data["truncated"] == true
        || data["omitted"].as_u64().unwrap_or_default() > issues.len() as u64
        || issues.iter().any(|i| i["kind"] != "skipped");
    let mut summary = json!({});
    for key in ["count", "scanned", "sources", "omitted", "truncated"] {
        summary[key] = data[key].clone();
    }
    if runtime.chinese {
        let _ = write!(
            text,
            "检查 {} 项，匹配 {} 项，跳过 {} 项。",
            data["scanned"], data["count"], data["omitted"]
        );
    } else {
        let _ = write!(
            text,
            "Scanned {}, matched {}, skipped {}.",
            data["scanned"], data["count"], data["omitted"]
        );
    }
    let mut response = Response::success("search", data, text);
    response.summary = summary;
    if limited {
        incomplete(&mut response, "search_incomplete");
    }
    Ok(response)
}

fn duplicates(data: Value, chinese: bool) -> Result<Response> {
    let groups = array(&data, "groups")?;
    let mut text = String::new();
    let mut files = 0;
    for (index, group) in groups.iter().enumerate() {
        let members = group.as_array().ok_or("invalid_runtime_reply")?;
        files += members.len();
        let _ = writeln!(
            text,
            "{} {}",
            if chinese { "重复组" } else { "Group" },
            index + 1
        );
        for member in members {
            let _ = writeln!(
                text,
                "  #{}  {} B  {}",
                member["id"].as_str().ok_or("invalid_runtime_reply")?,
                member["size"],
                member["name"]
            );
        }
    }
    let skipped = data["skipped"].as_u64().ok_or("invalid_runtime_reply")?;
    let summary = json!({"groups":groups.len(),"files":files,"skipped":skipped});
    if chinese {
        let _ = write!(
            text,
            "共 {} 组，{files} 个文件，跳过 {skipped} 项。",
            groups.len()
        );
    } else {
        let _ = write!(
            text,
            "{} groups, {files} files, {skipped} skipped.",
            groups.len()
        );
    }
    let mut response = Response::success("duplicates", data, text);
    response.summary = summary;
    if skipped != 0 {
        incomplete(&mut response, "duplicates_incomplete");
    }
    Ok(response)
}

pub fn maintenance(runtime: &mut Runtime, name: &str, args: &ArgMatches) -> Result<Response> {
    let sync = name == "sync";
    let mirror = sync && args.get_flag("mirror");
    let mode = if !sync {
        4
    } else if mirror {
        6
    } else {
        5
    };
    let path = if sync {
        path_text(&absolute(arg(args, "directory")?)?)?
    } else {
        String::new()
    };
    let session = runtime.session;
    let request = |proof| Command::Maintain {
        session,
        mode,
        path: path.clone(),
        proof,
        selected: vec![],
    };
    let Some(Payload::Comparison(bytes)) = runtime.call(request(String::new()))?.pop() else {
        return Err("invalid_runtime_reply".into());
    };
    let mut data: Value = serde_json::from_slice(&bytes)?;
    if !sync {
        return duplicates(data, runtime.chinese);
    }
    let proof = data["proof"]
        .as_str()
        .ok_or("invalid_runtime_reply")?
        .to_owned();
    if args
        .get_one::<String>("proof")
        .is_some_and(|expected| expected != &proof)
    {
        return Err("source_changed".into());
    }
    let apply = args.get_flag("apply");
    let mut counts = json!({"add":0,"overwrite":0,"delete":0,"keep":0,"equal":0});
    let mut text = String::new();
    for row in data["rows"].as_array_mut().ok_or("invalid_runtime_reply")? {
        // "removed" in a comparison also includes archive-only files that
        // ordinary synchronization explicitly keeps.
        let (action, zh) = match row["status"].as_str() {
            Some("added") => ("add", "新增"),
            Some("changed") => ("overwrite", "覆盖"),
            Some("removed") if mirror => ("delete", "删除"),
            Some("removed") => ("keep", "保留"),
            Some("equal") => ("equal", "相同"),
            _ => return Err("invalid_runtime_reply".into()),
        };
        counts[action] = json!(counts[action].as_u64().unwrap_or_default() + 1);
        row["action"] = json!(action);
        let _ = writeln!(
            text,
            "{}  {}",
            if runtime.chinese { zh } else { action },
            row["name"]
        );
    }
    let changes = data["changes"].as_u64().ok_or("invalid_runtime_reply")?;
    let mut response = Response::success(name, data, String::new());
    response.summary = json!({"actions":counts,"changes":changes,"mirror":mirror,"applied":false,"dry_run":!apply});
    if apply && changes != 0 {
        if counts["overwrite"] != 0 && !args.get_flag("overwrite") {
            return Err(Failure::new("overwrite_required"));
        }
        if counts["delete"] != 0 && !args.get_flag("delete") {
            return Err(Failure::new("delete_required"));
        }
        // Rebuild the plan in the same session. A changed source invalidates
        // the proof before the runtime can queue the archive replacement.
        let result = runtime.task(name, request(proof.clone()))?;
        response.summary["task"] = result.summary;
        response.summary["applied"] = true.into();
        response.exit = result.exit;
        response.status = result.status;
        response.warnings = result.warnings;
        response.error_code = result.error_code;
    }
    let label = match (runtime.chinese, apply, changes) {
        (true, _, 0) => "无需同步",
        (false, _, 0) => "Already in sync",
        (true, false, _) => "同步预演",
        (false, false, _) => "Preview",
        (true, true, _) => "已执行同步",
        (false, true, _) => "Sync applied",
    };
    let _ = write!(
        text,
        "{label}  +{}  ~{}  -{}",
        counts["add"], counts["overwrite"], counts["delete"]
    );
    if !apply {
        let _ = write!(text, "\n--proof {proof}");
    }
    response.text = text;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use xdzip_io::StreamDirectory;

    fn cli(argv: &[&str]) -> Value {
        let args = crate::args::command(false)
            .try_get_matches_from(std::iter::once("xdzip").chain(argv.iter().copied()))
            .unwrap();
        let (name, matches) = args.subcommand().unwrap();
        let result = crate::execute(name, matches, false, false).unwrap();
        assert_eq!(result.exit, 0);
        result.data
    }

    #[test]
    fn cli_matches_desktop_discovery_and_maintenance_reports() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip");
        let archive = path_text(&fixtures.join("normal.zip")).unwrap();
        let mut desktop = Runtime::new(false, false, false).unwrap();
        desktop.open(archive.clone(), None).unwrap();
        let query = discovery::Request {
            session: desktop.session,
            options: json!({"scope":"current","place":{"source":archive,"layers":[]},
                "prefix":"旅行/","needle":"旅行","filter":"ext:txt","depth":0,"suffixes":[".zip"]})
            .to_string(),
            selectors: vec![],
            output: String::new(),
        };
        let Some(Payload::Discovery(bytes)) = desktop.call(Command::Discover(query)).unwrap().pop()
        else {
            panic!("missing discovery report")
        };
        let hits = cli(&[
            "search", &archive, "旅行", "--in", "旅行", "--filter", "ext:txt",
        ]);
        assert_eq!(hits["rows"][0]["hit"]["column"], 2);
        assert_eq!(hits, serde_json::from_slice::<Value>(&bytes).unwrap());

        let source = StreamDirectory::new().unwrap();
        let path = source.path().unwrap();
        std::fs::write(path.join("added.txt"), b"added").unwrap();
        let folder = path_text(&path).unwrap();
        let archive = path_text(&fixtures.join("tree-layout.zip")).unwrap();
        let mut desktop = Runtime::new(false, false, false).unwrap();
        desktop.open(archive.clone(), None).unwrap();
        for mode in [4, 5, 6] {
            let command = Command::Maintain {
                session: desktop.session,
                mode,
                path: if mode == 4 {
                    String::new()
                } else {
                    folder.clone()
                },
                proof: String::new(),
                selected: vec![],
            };
            let Some(Payload::Comparison(bytes)) = desktop.call(command).unwrap().pop() else {
                panic!("missing maintenance report")
            };
            let mut report = match mode {
                4 => cli(&["duplicates", &archive]),
                5 => cli(&["sync", &archive, &folder]),
                _ => cli(&["sync", &archive, &folder, "--mirror"]),
            };
            if mode != 4 {
                for row in report["rows"].as_array_mut().unwrap() {
                    row.as_object_mut().unwrap().remove("action");
                }
            }
            assert_eq!(report, serde_json::from_slice::<Value>(&bytes).unwrap());
        }
    }
}
