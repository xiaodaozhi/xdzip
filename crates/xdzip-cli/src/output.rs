use serde::Serialize;
use serde_json::{Value, json};
use std::io::{self, Write};

// Keep portable archive names, manifests and structured responses independent of the host.
pub(crate) fn disk_path(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) && path.contains('/') {
        path.replace('/', "\\").into()
    } else {
        path.into()
    }
}

pub(crate) fn quoted_disk_path(path: &str) -> String {
    let quoted = format!("{path:?}");
    if cfg!(windows) {
        // Debug escapes controls and quotes. Only separators should appear literally.
        quoted.replace("\\\\", "\\").replace('/', "\\")
    } else {
        quoted
    }
}

pub type Result<T> = std::result::Result<T, Failure>;

#[derive(Debug)]
pub struct Failure {
    pub code: String,
    pub exit: i32,
    pub summary: Value,
}
impl Failure {
    pub fn new(code: impl Into<String>) -> Self {
        let code = code.into();
        let exit = match code.as_str() {
            "cancelled" => 130,
            "invalid_search" => 2,
            "unsupported_system"
            | "interaction_required"
            | "overwrite_required"
            | "delete_required"
            | "authorization_required"
            | "manual_install"
            | "desktop_unavailable"
            | "installation_busy"
            | "invalid_installation"
            | "unsafe_installation"
            | "installation_mismatch"
            | "user_directory_unavailable"
            | "command_conflict" => 3,
            _ => 1,
        };
        Self {
            code,
            exit,
            summary: json!({}),
        }
    }
    pub fn usage(code: &str) -> Self {
        Self {
            exit: 2,
            ..Self::new(code)
        }
    }
}
impl From<std::io::Error> for Failure {
    fn from(_: std::io::Error) -> Self {
        Self::new("io_error")
    }
}
impl From<&str> for Failure {
    fn from(code: &str) -> Self {
        Self::new(code)
    }
}
impl From<serde_json::Error> for Failure {
    fn from(_: serde_json::Error) -> Self {
        Self::new("invalid_json")
    }
}

#[derive(Serialize)]
pub struct Response {
    pub schema_version: u32,
    pub command: String,
    pub status: String,
    pub error_code: String,
    pub data: Value,
    pub summary: Value,
    pub warnings: Vec<String>,
    #[serde(skip)]
    pub text: String,
    #[serde(skip)]
    pub exit: i32,
}
pub(crate) fn check_progress(verified: u64, total: u64, chinese: bool) -> String {
    if chinese {
        format!("已验证 {verified} / {total} 条记录")
    } else {
        format!("Verified {verified} / {total} records")
    }
}

impl Response {
    pub fn success(command: &str, data: Value, text: String) -> Self {
        Self {
            schema_version: 1,
            command: command.into(),
            status: "succeeded".into(),
            error_code: String::new(),
            data,
            summary: json!({}),
            warnings: vec![],
            text,
            exit: 0,
        }
    }
    pub fn failure(command: &str, error: Failure) -> Self {
        let status = if error.exit == 130 {
            "cancelled"
        } else if error
            .summary
            .get("committed_files")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            > 0
        {
            "partial"
        } else {
            "failed"
        };
        Self {
            status: status.into(),
            error_code: error.code,
            summary: error.summary,
            exit: error.exit,
            ..Self::success(command, Value::Null, String::new())
        }
    }
    pub fn emit(&self, json_mode: bool, chinese: bool) -> i32 {
        let result = if json_mode {
            serde_json::to_writer(io::stdout().lock(), self)
                .map_err(io::Error::other)
                .and_then(|_| writeln!(io::stdout().lock()))
        } else if self.status == "partial"
            && matches!(self.command.as_str(), "search" | "duplicates")
        {
            writeln!(io::stdout().lock(), "{}", self.text).and_then(|_| {
                writeln!(
                    io::stderr().lock(),
                    "xdzip: {} ({})",
                    explanation(&self.error_code, chinese, false),
                    self.error_code
                )
            })
        } else if self.exit != 0 {
            let mut stderr = io::stderr().lock();
            let printed = if self.error_code.is_empty()
                || (self.command == "hash" && self.error_code == "checksum_mismatch")
                || ((self.command == "convert" || self.command == "volumes")
                    && self.data["results"].is_array())
            {
                writeln!(stderr, "{}", self.text)
            } else {
                writeln!(
                    stderr,
                    "xdzip: {} ({})",
                    explanation(&self.error_code, chinese, self.command == "test"),
                    self.error_code
                )
            };
            printed.and_then(|_| {
                if self.command == "add" && self.error_code == "name_collision" {
                    let hint = if chinese {
                        "请更改输入名称，或选择压缩包中已有的其他目录，例如"
                    } else {
                        "Rename the input or select another existing archive directory, for example"
                    };
                    writeln!(
                        stderr,
                        "{hint}\nxdzip add archive.zip file.txt --into other-folder"
                    )?;
                }
                if self.command == "add" && self.error_code == "interaction_required" {
                    let hint = if chinese {
                        "请在交互终端运行"
                    } else {
                        "Run in an interactive terminal"
                    };
                    writeln!(stderr, "{hint}\nxdzip add archive.zip file.txt")?;
                }
                if self.command == "test" {
                    if let (Some(verified), Some(total)) = (
                        self.summary["verified_records"].as_u64(),
                        self.summary["physical_records"].as_u64(),
                    ) {
                        writeln!(stderr, "{}", check_progress(verified, total, chinese))?;
                    }
                    return Ok(());
                }
                if self.text.is_empty()
                    && let Some(committed) = self.summary["committed_files"].as_u64()
                {
                    let skipped = self.summary["skipped_files"].as_u64().unwrap_or(0);
                    if chinese {
                        writeln!(
                            stderr,
                            "已提交 {committed} 个文件，已跳过 {skipped} 个文件。"
                        )
                    } else {
                        writeln!(stderr, "{committed} files committed, {skipped} skipped.")
                    }
                } else {
                    Ok(())
                }
            })
        } else {
            writeln!(io::stdout().lock(), "{}", self.text)
        };
        if result.is_err() { 1 } else { self.exit }
    }
}

fn explanation(code: &str, chinese: bool, checking: bool) -> &'static str {
    let (zh, en) = match code {
        "overwrite_required" => (
            "替换已有文件需要 --overwrite。",
            "Use --overwrite to replace changed files.",
        ),
        "delete_required" => (
            "镜像删除需要 --delete。",
            "Use --delete to authorize mirror deletions.",
        ),
        "search_incomplete" => ("部分内容未能搜索。", "Some content could not be searched."),
        "duplicates_incomplete" => ("部分文件未能检查。", "Some files could not be checked."),
        "invalid_manifest" => ("校验清单格式无效。", "Invalid checksum manifest."),
        "invalid_algorithm" => ("不支持此摘要算法。", "Unsupported digest algorithm."),
        "cancelled" if checking => ("已取消完整性检查", "Archive check cancelled"),
        "integrity_error" if checking => {
            ("压缩文件未通过完整性检查", "Archive integrity check failed")
        }
        "source_changed" if checking => (
            "来源已变化，请重新打开压缩文件再检查",
            "The source changed. Reopen the archive before checking again",
        ),
        "file_quota" | "task_quota" | "resource_limit" if checking => (
            "检查超出资源限额，未能完成",
            "The archive check exceeded a resource limit",
        ),
        "interaction_required" => (
            "需要密码或重名决定，请提供相应选项或在交互终端运行",
            "A password or conflict decision is required; provide options or use an interactive terminal",
        ),
        "manual_install" => (
            "当前安装不能自动替换，请使用检查、下载或管理式安装",
            "This installation requires manual replacement; use check, download or a managed installation",
        ),
        "incompatible_output" => (
            "无法同时使用 JSON 和流式输出",
            "JSON and streaming output cannot be combined",
        ),
        "invalid_arguments" => (
            "参数组合无效，请查看命令帮助",
            "Invalid arguments. Check the command help",
        ),
        "invalid_selection" => (
            "请按命令要求选择同一目录中的文件或目录",
            "Select the required entries from one archive folder",
        ),
        "entry_name_invalid" => (
            "请输入单个有效名称，不含路径",
            "Provide one valid name without a path",
        ),
        "invalid_pattern" => ("包含或排除规则无效", "Invalid include or exclude pattern"),
        "ambiguous_member" => (
            "存在同名物理记录，请使用 --entry-id 选择",
            "Duplicate members require --entry-id",
        ),
        "member_not_found" | "directory_not_found" => (
            "压缩包中的路径不存在",
            "The archive member path does not exist",
        ),
        "unsupported_feature" => (
            "该格式或归档特性不支持本次操作",
            "The archive format or feature does not support this operation",
        ),
        "entry_name_unrepresentable" => (
            "该归档格式无法原样保存一个或多个输入名称",
            "The archive format cannot store one or more input names exactly",
        ),
        "input_changed" => (
            "要添加的文件或文件夹已变化，请重新选择",
            "A file or folder selected for addition changed. Select it again",
        ),
        "input_collision" => (
            "多个输入名称在归档内冲突，请先调整名称",
            "Input names conflict in the archive. Rename one before continuing",
        ),
        "name_collision" | "entry_name_exists" => (
            "压缩包中已有相同路径的条目",
            "An entry with the same archive path already exists",
        ),
        "protected_source" => (
            "不能覆盖本次操作的输入文件",
            "An input file cannot be overwritten",
        ),
        "unsafe_target" => (
            "目标目录未通过安全授权，请检查所有权、权限和链接",
            "Destination authorization failed; check ownership, permissions and links",
        ),
        "destination_access_denied" => (
            "当前账户无法写入所选位置，请检查目录的写入权限",
            "This account cannot write to the selected location. Check the directory permissions",
        ),
        "destination_missing" => (
            "解压目标或其重定向位置不存在，请重新选择目录",
            "The extraction destination or its redirected location does not exist; select a directory again",
        ),
        "destination_type" => (
            "这个位置不是受支持的解压目录，请重新选择",
            "This location is not a supported extraction directory; select a directory again",
        ),
        "target_changed" => (
            "解压目标已变化，请检查目标后重试",
            "The extraction destination changed; check it before retrying",
        ),
        "unsupported_filesystem" => (
            "目标文件系统不支持本次写入，请选择本机磁盘上的其他目录",
            "The destination filesystem cannot publish this output; choose another folder on a local disk",
        ),
        "sfx_stub_missing" | "sfx_stub_invalid" => (
            "自解压组件缺失或损坏，请重新安装完整程序",
            "The self-extraction component is missing or damaged; reinstall the complete application",
        ),
        "command_conflict" => (
            "命令入口已存在或已被修改，原文件保持不变",
            "The command registration exists or has changed; its files were preserved",
        ),
        "cancelled" => (
            "操作已取消，已完成的文件保留",
            "Cancelled; already committed files remain",
        ),
        "source_io" => ("无法读取输入文件", "The input file could not be read"),
        "keyfile_unreadable" => (
            "无法打开 PEA 密钥文件",
            "The PEA key file could not be opened",
        ),
        "keyfile_empty" => ("PEA 密钥文件为空", "The PEA key file is empty"),
        "network" => (
            "无法连接更新服务",
            "The update service could not be reached",
        ),
        "rate_limited" => (
            "更新服务限流，请稍后重试",
            "The update service is rate limited; try again later",
        ),
        _ => (
            "操作未完成，请根据错误码检查输入和当前状态",
            "The operation did not complete; check the error code, inputs and current state",
        ),
    };
    if chinese { zh } else { en }
}

pub fn identity() -> Value {
    json!({"product":"xdzip", "component":"cli", "version":env!("XDZIP_DISPLAY_VERSION"), "build":env!("XDZIP_BUILD").parse::<u32>().unwrap(), "revision":env!("XDZIP_REVISION"), "dirty":env!("XDZIP_DIRTY")=="true", "channel":env!("XDZIP_CHANNEL"), "configuration":env!("XDZIP_CONFIGURATION"), "distribution":env!("XDZIP_DISTRIBUTION"), "platform":std::env::consts::OS, "architecture":std::env::consts::ARCH})
}
pub fn version_text() -> String {
    format!(
        "xdzip {} (build {}, {}{})",
        env!("XDZIP_DISPLAY_VERSION"),
        env!("XDZIP_BUILD"),
        env!("XDZIP_REVISION"),
        if env!("XDZIP_DIRTY") == "true" {
            ", dirty"
        } else {
            ""
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_paths_in_human_output() {
        let drive = "C:/照片/旅行";
        let share = r"\\server\share/file.txt";
        if cfg!(windows) {
            assert_eq!(disk_path(drive), r"C:\照片\旅行");
            assert_eq!(disk_path(share), r"\\server\share\file.txt");
            assert_eq!(quoted_disk_path(share), r#""\\server\share\file.txt""#);
            assert_eq!(quoted_disk_path("//server/share"), r#""\\server\share""#);
        } else {
            assert_eq!(disk_path(drive), drive);
            assert_eq!(disk_path(share), share);
            assert_eq!(quoted_disk_path(share), format!("{share:?}"));
        }
        assert_eq!(quoted_disk_path("file\nname"), r#""file\nname""#);
    }
}
