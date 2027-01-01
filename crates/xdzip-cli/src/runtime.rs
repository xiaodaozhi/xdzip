use crate::{
    output::{Failure, Response, Result, check_progress},
    terminal,
};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::mpsc, thread, time::Duration};
use xdzip_runtime::{
    extraction::{self, ConflictPolicy, Snapshot, Status},
    service::{self, Command, Payload},
};
use zeroize::Zeroizing;

pub struct Runtime {
    pub client: service::Client,
    events: mpsc::Receiver<service::Event>,
    join: Option<thread::JoinHandle<()>>,
    tasks: VecDeque<Snapshot>,
    pub session: u64,
    pub format: String,
    pub source_group: String,
    pub volume_name: String,
    pub interactive: bool,
    pub chinese: bool,
    pub secret: Option<Zeroizing<String>>,
    pub secret_from_stdin: bool,
    pub pea_keyfile: Option<extraction::PeaKeyfile>,
}
impl Runtime {
    pub fn new(interactive: bool, chinese: bool, secret_from_stdin: bool) -> Result<Self> {
        Self::for_command(interactive, chinese, secret_from_stdin, false)
    }
    pub fn for_command(
        interactive: bool,
        chinese: bool,
        secret_from_stdin: bool,
        catalog_only: bool,
    ) -> Result<Self> {
        if let crate::installation::Context::Desktop(_, Some(worker)) =
            crate::installation::context()?
        {
            xdzip_codec_native::configure_worker(worker)
                .map_err(|_| Failure::new("invalid_installation"))?;
        }
        let (client, mut receiver) = if catalog_only {
            service::start_catalog()
        } else {
            service::start_complete()
        }?;
        let (tx, events) = mpsc::sync_channel(4);
        let join = thread::spawn(move || {
            while let Some(event) = receiver.receive() {
                if tx.send(event).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            client,
            events,
            join: Some(join),
            tasks: VecDeque::new(),
            session: 0,
            format: String::new(),
            source_group: String::new(),
            volume_name: String::new(),
            interactive,
            chinese,
            secret: None,
            secret_from_stdin,
            pea_keyfile: None,
        })
    }
    fn next(&mut self, request: Option<u64>, task: Option<u64>) -> Result<service::Event> {
        loop {
            if terminal::interrupted() {
                if let Some(id) = request {
                    let _ = self.client.cancel(id);
                }
                if let Some(id) = task {
                    let _ = self.client.cancel_task(id);
                }
            }
            match self.events.recv_timeout(Duration::from_millis(100)) {
                Ok(event) => return Ok(event),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err("runtime_closed".into()),
            }
        }
    }
    pub fn call(&mut self, command: Command) -> Result<Vec<Payload>> {
        let id = self
            .client
            .submit_wait(command)
            .map_err(|_| Failure::new("runtime_busy"))?;
        let mut results = vec![];
        loop {
            let event = self.next(Some(id), None)?;
            match event.payload {
                Payload::Task(s) => self.tasks.push_back(*s),
                Payload::Finished(error) if event.request == id => {
                    if error.is_empty() {
                        return Ok(results);
                    }
                    return Err(error.into());
                }
                Payload::RuntimeFault => return Err("runtime_fault".into()),
                payload if event.request == id => results.push(payload),
                _ => {}
            }
        }
    }
    pub fn open(&mut self, path: String, filename_encoding: Option<&str>) -> Result<()> {
        if filename_encoding
            .is_some_and(|label| xdzip_codec_api::names::filename_encoding(label).is_none())
        {
            return Err(Failure::usage("invalid_filename_encoding"));
        }
        let mut attempted = self.pea_keyfile.is_some() || self.secret.is_some();
        if attempted && self.secret_from_stdin && self.secret.is_none() {
            self.secret = Some(terminal::password(true, self.interactive, self.chinese)?);
        }
        loop {
            let command = if self.secret.is_some() || self.pea_keyfile.is_some() {
                let text = self
                    .secret
                    .as_ref()
                    .map_or_else(String::new, |secret| secret.as_str().to_owned());
                let mut password = extraction::Password::new(text).map_err(Failure::from)?;
                if let Some(keyfile) = &self.pea_keyfile {
                    password = password.with_pea_keyfile(keyfile.clone());
                }
                Command::OpenWithPassword {
                    path: path.clone(),
                    password,
                    encoding: filename_encoding.map(str::to_owned),
                }
            } else if let Some(encoding) = filename_encoding {
                Command::OpenWithFilenameEncoding {
                    path: path.clone(),
                    encoding: encoding.to_owned(),
                }
            } else {
                Command::Open(path.clone())
            };
            match self.call(command) {
                Ok(pages) => return self.opened(pages),
                Err(error)
                    if matches!(
                        error.code.as_str(),
                        "password_required" | "wrong_password" | "password_or_integrity"
                    ) =>
                {
                    if attempted && (self.secret_from_stdin || !self.interactive) {
                        return Err(error);
                    }
                    self.secret = Some(terminal::password(
                        self.secret_from_stdin && !attempted,
                        self.interactive,
                        self.chinese,
                    )?);
                    attempted = true;
                }
                Err(error) => return Err(error),
            }
        }
    }
    pub fn open_verified_archive(&mut self, path: String, size: u64, sha256: String) -> Result<()> {
        let pages = self.call(Command::OpenVerifiedArchive { path, size, sha256 })?;
        self.opened(pages)
    }

    fn opened(&mut self, pages: Vec<Payload>) -> Result<()> {
        for page in pages {
            let (session, format) = match page {
                Payload::Page {
                    session,
                    format,
                    source_group,
                    volume_name,
                    ..
                } => {
                    self.source_group = source_group;
                    self.volume_name = volume_name;
                    (session, format)
                }
                Payload::CatalogOpened { session, format } => (session, format),
                _ => continue,
            };
            self.session = session;
            self.format = format.label().into();
            return Ok(());
        }
        Err("invalid_archive".into())
    }
    pub fn preview_output(&mut self, request: Command) -> Result<Response> {
        use std::fmt::Write;
        let Some(Payload::OutputPlan(plan)) = self.call(request)?.pop() else {
            return Err("invalid_runtime_reply".into());
        };
        let number = |n: Option<u64>| {
            n.map(|v| v.to_string()).unwrap_or_else(|| {
                if self.chinese {
                    "未知".into()
                } else {
                    "unknown".into()
                }
            })
        };
        let target = crate::output::quoted_disk_path(&plan.target);
        let mut text = if self.chinese {
            format!(
                "解压预览  {target}\n预计写入 {} B，可用 {} B，冲突 {}，无法处理 {}\n",
                number(plan.required),
                number(plan.available),
                plan.conflicts,
                plan.blocked
            )
        } else {
            format!(
                "Extraction preview  {target}\nRequired {} B, available {} B, conflicts {}, blocked {}\n",
                number(plan.required),
                number(plan.available),
                plan.conflicts,
                plan.blocked
            )
        };
        let entries=plan.items.iter().map(|item|{
            let path = crate::output::quoted_disk_path(&item.path);
            let _=writeln!(text,"{}\t{:?}\t{path}\t{}",item.action,item.source,item.reason);
            serde_json::json!({"id":item.id,"source":item.source,"path":item.path,"directory":item.directory,"action":item.action,"reason":item.reason,"conflict":item.conflict})
        }).collect::<Vec<_>>();
        let mut response = Response::success(
            "extract",
            serde_json::json!({"dry_run":true,"target":plan.target,"entries":entries}),
            text,
        );
        response.summary = serde_json::json!({"entries":plan.entries,"required_bytes":plan.required,"available_bytes":plan.available,"insufficient_space":plan.insufficient(),"conflicts":plan.conflicts,"blocked":plan.blocked,"committed_files":0,"findings":plan.metadata.finding_count});
        if plan.insufficient() {
            response.warnings.push("disk_full".into());
        }
        if plan.blocked != 0 {
            response.warnings.push("blocked_entries".into());
        }
        Ok(response)
    }
    pub fn select(
        &mut self,
        members: Vec<String>,
        ids: Vec<u64>,
        directory: String,
    ) -> Result<(Vec<String>, String)> {
        let result = self.call(Command::SelectMembers {
            session: self.session,
            members,
            entry_ids: ids,
            directory,
        })?;
        for payload in result {
            if let Payload::Selected {
                selected,
                directory,
            } = payload
            {
                return Ok((selected, directory));
            }
        }
        Err("invalid_runtime_reply".into())
    }
    pub fn find(
        &mut self,
        filter: &str,
        scope: &str,
        start: Option<u64>,
        page_limit: Option<u64>,
    ) -> Result<Response> {
        use std::fmt::Write;
        if filter.trim().is_empty() || filter.len() > 1024 {
            return Err(Failure::usage("invalid_search"));
        }
        let (_, directory) = self.select(Vec::new(), Vec::new(), scope.to_owned())?;
        let paged = start.is_some() || page_limit.is_some();
        let start = start.unwrap_or(0);
        let limit = page_limit.unwrap_or(if paged { 128 } else { 100_000 });
        let mut entries = Vec::new();
        let mut text = String::new();
        let mut retained = 0usize;
        let (mut query, mut generation, mut revision, mut offset) = (0, 0, 0, 0);
        let total = loop {
            let replies = self.call(Command::Browse {
                remember: vec![],
                session: self.session,
                directory: directory.clone(),
                text: filter.to_owned(),
                sort: 0,
                focus_entry: 0,
                query,
                generation,
                revision,
                offset,
            })?;
            let Some(Payload::Page {
                key, rows, total, ..
            }) = replies.into_iter().next()
            else {
                return Err("invalid_runtime_reply".into());
            };
            if !paged && total > limit {
                return Err("resource_limit".into());
            }
            query = key.query.get();
            generation = key.generation.get();
            revision = key.revision.get();
            if offset < start {
                // A new result always starts at zero. Seek directly within its frozen order.
                offset = start;
                if offset >= total {
                    break total;
                }
                continue;
            }
            if rows.is_empty() && offset < total {
                return Err("invalid_runtime_reply".into());
            }
            for row in rows.into_iter().take(limit as usize - entries.len()) {
                let size = row.size_known.then_some(row.size);
                let _ = writeln!(
                    text,
                    "{:>6} {:>12} {}",
                    row.id,
                    size.map_or("?".into(), |v| v.to_string()),
                    row.name
                );
                let value = json!({"id":row.id,"display_name":row.name,"size":size,
                    "method":row.method,"modified_dos":row.modified_dos,"directory":row.directory,
                    "encrypted":row.encrypted,"warning":row.warning});
                retained += serde_json::to_vec(&value)?.len();
                if retained + text.len() > 16 * 1024 * 1024 {
                    return Err("resource_limit".into());
                }
                entries.push(value);
                offset += 1;
            }
            if offset >= total || entries.len() as u64 >= limit {
                break total;
            }
        };
        let mut response = Response::success(
            "find",
            json!({"format":self.format,"offset":start,"total":total,
            "next_offset":(offset<total).then_some(offset),"entries":entries}),
            text.trim_end().into(),
        );
        response.summary = json!({"entries":entries.len()});
        Ok(response)
    }
    pub fn diff(
        &mut self,
        path: String,
        exact: bool,
        text: bool,
        reverse: bool,
    ) -> Result<Response> {
        use std::fmt::Write;
        let Some(Payload::Comparison(bytes)) = self
            .call(Command::Compare {
                session: self.session,
                path,
                exact,
                text,
                reverse,
            })?
            .pop()
        else {
            return Err("invalid_runtime_reply".into());
        };
        let data: Value = serde_json::from_slice(&bytes)?;
        let mut output = String::new();
        let statuses = [
            ("added", "新增"),
            ("removed", "删除"),
            ("changed", "变化"),
            ("unverified", "未核实"),
            ("failed", "读取失败"),
            ("equal", "相同"),
        ];
        for (key, cn) in statuses {
            let _ = write!(
                output,
                "{} {}  ",
                if self.chinese { cn } else { key },
                data["summary"][key]
            );
        }
        for row in data["entries"].as_array().ok_or("invalid_runtime_reply")? {
            let status = row["status"].as_str().ok_or("invalid_runtime_reply")?;
            let label = if self.chinese {
                statuses
                    .iter()
                    .find(|(key, _)| *key == status)
                    .map_or(status, |(_, cn)| *cn)
            } else {
                status
            };
            let _ = write!(
                output,
                "\n{label}  {}",
                row["path"].as_str().unwrap_or_default()
            );
            if row["copies"] != 1 {
                let _ = write!(output, "  #{}", row["occurrence"]);
            }
            if let Some(reason) = row["reason"].as_str() {
                let _ = write!(output, "  ({reason})");
            }
            if let Some(lines) = row["lines"].as_array() {
                for line in lines {
                    let _ = write!(
                        output,
                        "\n  {}{}  {}",
                        line["sign"].as_str().unwrap_or_default(),
                        line["line"],
                        line["text"].as_str().unwrap_or_default()
                    );
                }
            }
        }
        let mut response = Response::success("diff", data, output);
        response.summary = response.data["summary"].clone();
        if response.summary["failed"] != 0 {
            response.status = "failed".into();
            response.exit = 1;
            response.error_code = "comparison_incomplete".into();
        }
        Ok(response)
    }
    pub fn analyze(&mut self) -> Result<Response> {
        use std::fmt::Write;
        let Some(Payload::Analysis(bytes)) = self
            .call(Command::Analyze {
                session: self.session,
            })?
            .pop()
        else {
            return Err("invalid_runtime_reply".into());
        };
        let data: Value =
            serde_json::from_slice(&bytes).map_err(|_| Failure::new("invalid_runtime_reply"))?;
        let tr = |zh: &'static str, en: &'static str| if self.chinese { zh } else { en };
        let stats = |value: &Value| {
            let number = |key: &str| value[key].as_u64().map_or("?".into(), |n| n.to_string());
            let ratio = value["ratio_percent"]
                .as_f64()
                .map_or("?".into(), |n| format!("{n:.2}%"));
            format!(
                "{} {}   {} B   {} B   {}",
                number("files"),
                tr("个文件", "files"),
                number("size"),
                number("packed_size"),
                ratio
            )
        };
        let mut text = format!(
            "{}   {}\n{}\n{}\n",
            self.format,
            stats(&data["total"]),
            tr(
                "原始大小、压缩大小、压缩率。问号表示未知或不适用。",
                "Original bytes, packed bytes, packed/original. ? means unknown or undefined."
            ),
            tr(
                "仅分析元数据。大小和 CRC32 相同的候选文件未经内容比对。",
                "Metadata only. Compare file contents to confirm possible duplicates."
            )
        );
        for (key, title) in [
            ("directories", tr("目录", "Directories")),
            ("types", tr("文件类型", "Types")),
            ("largest", tr("最大文件", "Largest files")),
            ("low_savings", tr("低收益文件", "Low savings")),
        ] {
            let _ = writeln!(text, "\n{title}");
            for item in data[key].as_array().ok_or("invalid_runtime_reply")? {
                let name = if item["other"] == true {
                    tr("其他", "Other")
                } else {
                    item["name"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            if key == "types" {
                                tr("无扩展名", "No extension")
                            } else {
                                tr("根目录", "Root")
                            }
                        })
                };
                let id = if matches!(key, "largest" | "low_savings") {
                    format!("#{} ", item["id"])
                } else {
                    String::new()
                };
                let _ = writeln!(text, "  {id}{name}   {}", stats(item));
            }
        }
        let _ = writeln!(
            text,
            "\n{}  {}",
            tr("疑似重复组", "Possible duplicate groups"),
            data["duplicate_groups"]
        );
        for group in data["duplicate_candidates"]
            .as_array()
            .ok_or("invalid_runtime_reply")?
        {
            let _ = writeln!(
                text,
                "  {} B   CRC32 {}   {} {}",
                group["size"],
                group["crc32"].as_str().unwrap_or_default(),
                group["files"],
                tr("个文件", "files")
            );
            for example in group["examples"]
                .as_array()
                .ok_or("invalid_runtime_reply")?
            {
                let _ = writeln!(
                    text,
                    "    #{} {}",
                    example["id"],
                    example["name"].as_str().unwrap_or_default()
                );
            }
        }
        let mut response = Response::success("analyze", data, text.trim_end().into());
        response.summary = response.data["total"].clone();
        Ok(response)
    }
    pub fn list(&mut self, args: &clap::ArgMatches) -> Result<Response> {
        let filters = crate::selection::Filters::parse(args)?;
        let lines = args.get_flag("jsonl");
        let mut rows = vec![];
        let mut text = String::new();
        let start = args.get_one::<u64>("offset").copied();
        let page_limit = args.get_one::<u64>("limit").copied();
        let paged = start.is_some() || page_limit.is_some();
        let start = start.unwrap_or(0);
        let limit = page_limit.unwrap_or(if lines {
            u64::MAX
        } else if paged {
            128
        } else {
            100_000
        });
        let mut offset = start;
        let mut retained_bytes = 0usize;
        let mut total;
        let mut count = 0u64;
        loop {
            let page;
            (page, total) = self.page(offset)?;
            if !paged && !lines && filters.is_none() && total > 100_000 {
                return Err("resource_limit".into());
            }
            for entry in page {
                offset += 1;
                if filters.as_ref().is_some_and(|rules| !rules.matches(&entry)) {
                    continue;
                }
                count += 1;
                if !lines {
                    use std::fmt::Write;
                    let _ = writeln!(
                        text,
                        "{:>6} {:>12} {}{}{}",
                        entry.id,
                        entry.size.map_or("?".into(), |n| n.to_string()),
                        if entry.encrypted { "[encrypted] " } else { "" },
                        if entry.warning { "[warning] " } else { "" },
                        entry.display_name
                    );
                }
                let value = json!({
                    "id": entry.id,
                    "path": entry.path,
                    "display_name": entry.display_name,
                    "size": entry.size,
                    "packed_size": entry.packed_size,
                    "method": entry.method,
                    "effective_method": entry.effective_method,
                    "directory": entry.directory,
                    "link": entry.link,
                    "payload_supported": entry.payload_supported,
                    "encrypted": entry.encrypted,
                    "warning": entry.warning,
                });
                if lines {
                    crate::pipeline::write_line(&value)?;
                } else {
                    if count > 100_000 {
                        return Err("resource_limit".into());
                    }
                    retained_bytes += serde_json::to_vec(&value)
                        .map_err(|_| Failure::new("invalid_runtime_reply"))?
                        .len();
                    if retained_bytes + text.len() > 16 * 1024 * 1024 {
                        return Err("resource_limit".into());
                    }
                    rows.push(value);
                }
                if count == limit && (paged || lines) {
                    break;
                }
            }
            if offset >= total || (count == limit && (paged || lines)) {
                break;
            }
        }
        let mut response = Response::success(
            "list",
            json!({"format":self.format,"offset":start,"total":total,"next_offset":if offset < total { Some(offset) } else { None },"entries":rows}),
            text.trim_end().into(),
        );
        response.summary = json!({"entries":count});
        Ok(response)
    }
    pub fn task(&mut self, command: &str, intent: Command) -> Result<Response> {
        let replies = self.call(intent)?;
        let id = replies
            .into_iter()
            .find_map(|p| {
                if let Payload::TaskAccepted(id) = p {
                    Some(id)
                } else {
                    None
                }
            })
            .ok_or("invalid_runtime_reply")?;
        let mut prompt = 0;
        let mut password_prompt = 0;
        let mut password_attempted = false;
        let mut interaction_failure = None;
        let mut last_progress = std::time::Instant::now();
        loop {
            let snapshot = if let Some(snapshot) = self.tasks.pop_front() {
                snapshot
            } else {
                match self.next(None, Some(id))?.payload {
                    Payload::Task(s) => *s,
                    Payload::RuntimeFault => return Err("runtime_fault".into()),
                    _ => continue,
                }
            };
            if snapshot.id != id {
                continue;
            }
            if terminal::interrupted() {
                let _ = self.client.cancel_task(id);
            }
            if self.interactive
                && last_progress.elapsed() >= Duration::from_millis(500)
                && !snapshot.status.terminal()
            {
                if command == "test" {
                    eprintln!(
                        "{}",
                        check_progress(
                            snapshot.verified_records,
                            snapshot.physical_records,
                            self.chinese
                        )
                    );
                } else {
                    eprintln!(
                        "{}: {} bytes read, {} bytes committed",
                        snapshot.status.code(),
                        snapshot.read_bytes,
                        snapshot.committed_bytes
                    );
                }
                last_progress = std::time::Instant::now();
            }
            if snapshot.status.terminal() {
                let summary = summary(&snapshot);
                if let Some(code) = interaction_failure {
                    return Err(Failure {
                        summary,
                        ..Failure::new(code)
                    });
                }
                if snapshot.status != Status::Succeeded {
                    let code = if snapshot.status == Status::Cancelled {
                        "cancelled"
                    } else {
                        &snapshot.error
                    };
                    return Err(Failure {
                        summary,
                        ..Failure::new(code)
                    });
                }
                let check_kind = xdzip_codec_api::registry::formats()
                    .iter()
                    .find(|format| format.label == snapshot.format)
                    .map(|format| format.check_kind)
                    .ok_or("invalid_runtime_reply")?;
                let mut response = Response::success(
                    command,
                    json!({"format":snapshot.format, "output":snapshot.target, "check_kind":check_kind}),
                    if self.chinese {
                        format!(
                            "操作完成，已提交 {} 个文件，已跳过 {} 个文件。",
                            snapshot.committed_files, snapshot.skipped_files
                        )
                    } else {
                        format!(
                            "Completed, {} files committed, {} skipped.",
                            snapshot.committed_files, snapshot.skipped_files
                        )
                    },
                );
                if command == "extract" {
                    let label = if self.chinese {
                        "解压目录"
                    } else {
                        "Extracted to"
                    };
                    response.text.push_str(&format!(
                        "\n{label}: {}",
                        crate::output::disk_path(&snapshot.target)
                    ));
                }
                for detail in snapshot.details.iter() {
                    if let Some(original) = &detail.original_name {
                        let name = if command == "extract" {
                            crate::output::disk_path(&detail.name)
                        } else {
                            detail.name.as_str().into()
                        };
                        let label = if self.chinese { "原名" } else { "original" };
                        response
                            .text
                            .push_str(&format!("\n{name} ({label}: {original})"));
                    }
                }
                if command == "test" {
                    response.text = match (check_kind, self.chinese) {
                        ("structure_and_readability", true) => "结构与可读性检查完成，逐文件内容校验和不在本次检查的保证范围内。".into(),
                        ("structure_and_readability", false) => "Structure/readability check completed; per-file content checksums are not guaranteed.".into(),
                        ("format_declared_checks", true) => "已完成结构、可读性及格式声明的可用校验。".into(),
                        ("format_declared_checks", false) => "Structure, readability and available format-declared checks completed.".into(),
                        (_, true) => format!("测试完成，已校验 {} 个文件。", snapshot.verified_files),
                        (_, false) => format!("Test completed, {} files verified.", snapshot.verified_files),
                    };
                    response.text.push('\n');
                    response.text.push_str(&check_progress(
                        snapshot.verified_records,
                        snapshot.physical_records,
                        self.chinese,
                    ));
                }
                response.summary = summary;
                if snapshot.cleanup_warning || snapshot.outcome_uncertain {
                    response.exit = 1;
                    response.status = "warning".into();
                    response
                        .warnings
                        .push("cleanup_or_outcome_uncertain".into());
                }
                return Ok(response);
            }
            if terminal::interrupted() || interaction_failure.is_some() {
                continue;
            }
            if let Some(ref waiting) = snapshot.prompt
                && waiting.id != prompt
            {
                prompt = waiting.id;
                if !self.interactive {
                    interaction_failure = Some("interaction_required");
                    let _ = self.client.cancel_task(id);
                } else {
                    eprintln!("{}", waiting.name);
                    let answer = terminal::line(
                        if self.chinese {
                            "重名：[s]跳过，[r]改名，[o]覆盖，[c]取消："
                        } else {
                            "Conflict: [s]kip, [r]ename, [o]verwrite, [c]ancel: "
                        },
                        false,
                        32,
                    );
                    let policy = answer.as_ref().ok().and_then(|s| match s.trim() {
                        "s" => Some(ConflictPolicy::Skip),
                        "r" => Some(ConflictPolicy::Rename),
                        "o" if waiting.overwrite_allowed => Some(ConflictPolicy::Overwrite),
                        _ => None,
                    });
                    if let Some(policy) = policy {
                        let _ = self.client.decide_task(id, prompt, policy, false);
                    } else {
                        let _ = self.client.cancel_task(id);
                    }
                }
            }
            if let Some(ref waiting) = snapshot.password_prompt
                && waiting.id != password_prompt
            {
                password_prompt = waiting.id;
                let password = if !password_attempted && let Some(secret) = &self.secret {
                    Ok(secret.clone())
                } else if password_attempted && self.secret_from_stdin {
                    Err(Failure::new("password_or_integrity"))
                } else {
                    terminal::password(
                        self.secret_from_stdin && !password_attempted,
                        self.interactive,
                        self.chinese,
                    )
                };
                password_attempted = true;
                match password.and_then(|mut secret| {
                    extraction::Password::new(std::mem::take(&mut *secret)).map_err(Failure::from)
                }) {
                    Ok(secret) => {
                        let _ = self.client.respond_password(id, password_prompt, secret);
                    }
                    Err(error) => {
                        interaction_failure = Some(if error.code == "password_or_integrity" {
                            "password_or_integrity"
                        } else if error.exit == 130 {
                            "cancelled"
                        } else {
                            "interaction_required"
                        });
                        let _ = self.client.cancel_task(id);
                    }
                }
            }
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.secret = None;
        self.client.shutdown();
        while let Ok(event) = self.events.recv() {
            if matches!(event.payload, Payload::ShutdownReady) {
                break;
            }
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
fn summary(s: &Snapshot) -> Value {
    let mut result = json!({"files":s.files, "declared_bytes":s.total_known.then_some(s.declared_bytes), "decoded_bytes":s.decoded_bytes, "read_bytes":s.read_bytes, "verified_files":s.verified_files, "verified_bytes":s.verified_bytes, "committed_files":s.committed_files, "committed_bytes":s.committed_bytes, "skipped_files":s.skipped_files, "created_directories":s.created_directories, "output_parts":s.output_parts, "cleanup_warning":s.cleanup_warning, "outcome_uncertain":s.outcome_uncertain, "leftovers":s.leftovers});
    if s.kind == extraction::TaskKind::Check {
        result["physical_records"] = json!(s.physical_records);
        result["verified_records"] = json!(s.verified_records);
    }
    if s.kind == xdzip_runtime::extraction::TaskKind::Extract {
        let renamed: Vec<_> = s
            .details
            .iter()
            .filter_map(|d| {
                d.original_name
                    .as_ref()
                    .map(|original| json!({"original": original, "output": d.name}))
            })
            .collect();
        result["renamed"] = json!(renamed);
        result["omitted_details"] = json!(s.omitted_details);
        if s.status == Status::Succeeded || s.committed_files > 0 || s.created_directories > 0 {
            result["target"] = json!(s.target);
        }
    }
    result
}
