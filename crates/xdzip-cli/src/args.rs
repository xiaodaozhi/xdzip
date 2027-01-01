use clap::{Arg, ArgAction, Command};

fn flag(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .action(ArgAction::SetTrue)
        .help(help)
}
fn value(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name).long(name).help(help)
}
fn archive() -> Arg {
    Arg::new("archive")
        .required(true)
        .help("压缩包路径，只读操作可用 - 读取标准输入 / Archive path, use - for stdin on supported read commands")
}
fn filename_encoding() -> Arg {
    value(
        "filename-encoding",
        "指定 ZIP、TAR 或 PEA 未标记文件名的编码 / Charset for unlabelled ZIP, TAR or PEA filenames",
    )
}
fn pea_keyfile() -> Arg {
    value("keyfile", "PEA 密钥文件路径 / PEA key file path")
        .value_parser(clap::value_parser!(std::path::PathBuf))
}
fn inputs() -> Arg {
    Arg::new("inputs")
        .required_unless_present("stdin-name")
        .num_args(1..)
        .help("输入文件或目录 / Input files or directories")
}
fn stdin_name() -> Arg {
    value(
        "stdin-name",
        "将标准输入作为单个文件添加 / Add standard input under this file name",
    )
    .conflicts_with("password-stdin")
}
fn entry_ids() -> Arg {
    value("entry-id", "物理条目 ID / Physical entry ID")
        .action(ArgAction::Append)
        .value_parser(clap::value_parser!(u64).range(1..))
}
fn filters(command: Command) -> Command {
    command
        .arg(
            value(
                "include",
                "包含匹配的文件，可重复 / Include matching archive paths, repeatable",
            )
            .action(ArgAction::Append),
        )
        .arg(
            value(
                "exclude",
                "排除匹配的文件或目录，可重复 / Exclude matching archive paths, repeatable",
            )
            .action(ArgAction::Append),
        )
}
fn conflict() -> Arg {
    value("conflict", "重名策略 / Existing-file policy")
        .value_parser(["ask", "skip", "rename", "overwrite"])
        .default_value("ask")
}
fn report_lines() -> Arg {
    flag(
        "jsonl",
        "逐行输出记录和最终摘要 / Write JSON Lines records and a final summary",
    )
    .conflicts_with("json")
}

fn report(name: &'static str, about: &'static str) -> Command {
    Command::new(name)
        .about(about)
        .arg(archive())
        .arg(filename_encoding())
        .arg(pea_keyfile())
        .arg(flag(
            "password-stdin",
            "从标准输入读取密码 / Read password from stdin",
        ))
        .arg(report_lines())
}

pub fn command(chinese: bool) -> Command {
    let description = if chinese {
        "xdzip 命令行压缩工具\n不带参数显示帮助。压缩包中的路径使用正斜杠。密码不会作为命令行参数接收。"
    } else {
        "xdzip command-line archive tool\nNo arguments shows help. Member paths use forward slashes. Password values are never accepted in arguments."
    };
    let command = Command::new("xdzip").about(description).disable_version_flag(true)
        .arg(flag("version", "查询版本 / Print version").short('V'))
        .arg(flag("version-json", "构建身份 JSON / Build identity JSON"))
        .arg(flag("json", "机器可读结果，禁用交互 / JSON result, no interaction").global(true))
        .arg(flag("non-interactive", "不询问输入 / Never prompt").global(true))
        .arg(value("language", "帮助语言 / Help language").value_parser(["zh-CN", "en-US"]).global(true))
        .subcommand(Command::new("version").about("查询版本与构建身份 / Version and build identity"))
        .subcommand(Command::new("batch").about("每行读取一组 JSON 参数，逐行返回结果 / Run a JSON array of arguments per line and emit JSON Lines")
            .arg(Arg::new("file").default_value("-").help("批处理文件，默认从标准输入读取 / Batch file, defaults to standard input"))
            .arg(flag("fail-fast","首次失败时停止 / Stop at the first failure"))
            .arg(flag("jsonl","逐行输出 JSON（默认） / Emit JSON Lines (default)")))
        .subcommand(Command::new("delete").arg(value("save-as","将分卷修改另存为新卷组，指定不含编号的文件名 / Save split edits as a new group, without a part number")).about("删除同一目录下的文件或目录 / Delete entries in the same archive folder")
            .arg(archive()).arg(filename_encoding()).arg(entry_ids()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin"))
            .arg(Arg::new("members").num_args(1..).required_unless_present("entry-id").help("精确路径 / Exact member paths")))
        .subcommand(Command::new("rename").arg(value("save-as","将分卷修改另存为新卷组，指定不含编号的文件名 / Save split edits as a new group, without a part number")).about("重命名一个文件或目录 / Rename a single file or directory")
            .arg(archive()).arg(filename_encoding()).arg(entry_ids()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin"))
            .arg(Arg::new("members").num_args(1..=2).required(true).help("原路径和新名称，已指定 ID 时只需新名称 / Member path and new name, or just the new name with --entry-id")))
        .subcommand(Command::new("recover").about("扫描 ZIP、7z、RAR 或 TAR，导出已校验文件 / Scan ZIP, 7z, RAR or TAR and export verified files")
            .arg(archive()).arg(value("directory","在已有目录下新建恢复文件夹 / Create a new recovery folder under an existing directory").short('C')))
        .subcommand(Command::new("hash").about("计算文件摘要或验证校验清单 / Compute file digests or verify a checksum manifest")
            .arg(Arg::new("inputs").num_args(0..).help("本地文件、目录或验证根目录 / Local inputs or verification root"))
            .arg(value("archive","读取压缩文件中的条目 / Read entries from an archive").conflicts_with("inputs"))
            .arg(value("member","文件或目录路径，可重复 / File or folder path, repeatable").action(ArgAction::Append).requires("archive"))
            .arg(value("entry-id","物理条目 ID / Physical entry ID").action(ArgAction::Append).requires("archive").value_parser(clap::value_parser!(u64)))
            .arg(value("algorithm","摘要算法，默认 SHA-256 / Digest algorithm, defaults to SHA-256").short('a').value_parser(["crc32","md5","sha1","sha256","sha512","blake3","sha-1","sha-256","sha-512"]).ignore_case(true))
            .arg(value("output","创建新清单 / Write a new manifest").short('o'))
            .arg(value("check","验证清单 / Verify manifest").short('c').conflicts_with_all(["output","member","entry-id"]))
            .arg(filename_encoding().requires("archive")).arg(pea_keyfile().requires("archive"))
            .arg(flag("password-stdin","从标准输入读取压缩文件密码 / Read archive password from stdin").requires("archive")))
        .subcommand(report("search", "在文本文件中查找内容 / Search file contents for literal text")
            .arg(Arg::new("needle").required(true).help("区分大小写的文本 / Case-sensitive text"))
            .arg(value("filter","按名称或元数据筛选，例如 ext:txt / Filter names or metadata, e.g. ext:txt").default_value(""))
            .arg(value("in","限定压缩文件中的目录 / Search under this archive folder").default_value(""))
            .arg(value("depth","嵌套压缩文件深度，默认 0 / Nested archive depth, default 0")
                .value_parser(clap::value_parser!(u8).range(0..=8)).default_value("0")))
        .subcommand(report("duplicates", "按内容检查重复文件，只读 / Report duplicate file contents without modifying the archive"))
        .subcommand(report("sync", "将本地目录同步到压缩文件，默认预演 / Sync a local folder into the archive, preview by default")
            .arg(Arg::new("directory").required(true).help("本地来源目录 / Local source directory"))
            .arg(flag("dry-run","仅预演 / Preview only").conflicts_with("apply"))
            .arg(flag("apply","执行核实后的同步计划 / Apply the verified plan"))
            .arg(value("proof","要求与预演凭据一致 / Require this preview fingerprint").requires("apply"))
            .arg(flag("overwrite","允许替换内容不同的文件 / Allow replacing changed files").requires("apply"))
            .arg(flag("mirror","将压缩文件中独有的文件列为删除项 / Plan removal of archive-only files"))
            .arg(flag("delete","允许镜像同步删除文件 / Authorize mirror deletions").requires_all(["mirror","apply"])))
        .subcommand(Command::new("diff").arg(report_lines()).about("对比两个压缩包或压缩包与目录 / Compare two archives or an archive and a folder")
            .arg(Arg::new("base").required(true).help("基准路径 / Baseline"))
            .arg(archive().value_name("current")).arg(filename_encoding()).arg(pea_keyfile())
            .arg(flag("password-stdin","从标准输入读取压缩包密码 / Read active archive password from stdin"))
            .arg(flag("exact","读取文件内容精确比对 / Compare complete contents"))
            .arg(flag("text","精确比对并显示文本差异 / Include exact comparison and changed text lines"))
            .arg(value("extract-to","精确比对并提取新增及变化文件 / Verify and extract new and changed files")).arg(conflict()))
        .subcommand(Command::new("analyze").arg(report_lines()).about("仅根据元数据分析空间占用 / Analyze space usage from metadata only").arg(archive()).arg(filename_encoding()).arg(pea_keyfile()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin")))
        .subcommand(filters(Command::new("list").visible_alias("l").about("列举压缩包条目 / List physical archive entries").arg(archive()).arg(filename_encoding()).arg(pea_keyfile()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin"))
            .arg(Arg::new("offset").long("offset").value_parser(clap::value_parser!(u64).range(0..=xdzip_codec_api::MAX_WIM_ENTRIES as u64)).help("物理行偏移，从 0 开始 / Physical row offset, starting at 0"))
            .arg(Arg::new("limit").long("limit").value_parser(clap::value_parser!(u64).range(1..=4096)).help("分页条目数 1–4096 / Page size 1–4096")))
            .arg(flag("jsonl","每个条目输出一行 JSON / Write one JSON object per entry").conflicts_with("json")))
        .subcommand(Command::new("find").arg(report_lines()).about("按名称和元数据搜索 / Find entries by name and metadata")
            .arg(archive()).arg(filename_encoding()).arg(pea_keyfile()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin"))
            .arg(Arg::new("query").required(true).help("搜索条件，例如 *.txt -draft 或 ext:jpg,png size:>1M / Filter such as *.txt -draft or ext:jpg,png size:>1M"))
            .arg(value("in", "限定压缩包中的目录 / Search below this archive folder").default_value(""))
            .arg(Arg::new("offset").long("offset").value_parser(clap::value_parser!(u64).range(0..=xdzip_codec_api::MAX_WIM_ENTRIES as u64)).help("匹配行偏移，从 0 开始 / Match offset, starting at 0"))
            .arg(Arg::new("limit").long("limit").value_parser(clap::value_parser!(u64).range(1..=4096)).help("分页条目数 1–4096 / Page size 1–4096")))
        .subcommand(filters(Command::new("extract").visible_alias("x").about("安全解压 / Safely extract files").arg(archive())
            .arg(filename_encoding())
            .arg(pea_keyfile())
            .arg(flag("dry-run", "预览解压路径、冲突和空间，不写出 / Preview paths, conflicts and space without writing"))
            .arg(value("exclude-type", "排除扩展名，可重复 / Exclude an extension, repeatable").action(ArgAction::Append))
            .arg(flag("update-only", "仅替换已有文件 / Only replace existing files").conflicts_with_all(["new-only","conflict"]))
            .arg(flag("new-only", "仅新增文件 / Only add missing files").conflicts_with("conflict"))
            .arg(value("strip-components", "去掉前几层目录 / Remove leading directory components").value_parser(clap::value_parser!(u8).range(0..=63)).conflicts_with("flat"))
            .arg(flag("flat", "平铺文件，不保留目录 / Extract basenames only"))
            .arg(Arg::new("members").num_args(0..).help("压缩包中的精确路径 / Exact member paths"))
            .arg(value("directory", "目标目录 / Destination directory").short('C').default_value("."))
            .arg(value("entry-id", "物理条目 ID / Physical entry ID").action(ArgAction::Append).value_parser(clap::value_parser!(u64)))
            .arg(conflict().default_value("rename")).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin"))
            .arg(flag("allow-high-ratio", "允许高压缩比，保留硬限制 / Allow high ratios within hard limits")))
            .arg(flag("stdout","校验后将单个文件写入标准输出 / Write one verified file to stdout")
                .conflicts_with_all(["json","directory","dry-run","flat","update-only","new-only","strip-components","conflict","exclude-type","include","exclude"])))
        .subcommand(output_options(Command::new("create").visible_alias("c").about("创建压缩包 / Create an archive").arg(archive()).arg(inputs()).arg(stdin_name()).arg(value("format","创建到标准输出时指定格式 / Format when creating to stdout").value_parser(["zip","7z","tar","tar.gz"]).conflicts_with_all(["json","sha256","volume-size","conflict"])).arg(conflict())
            .arg(flag("sha256","同时生成 SHA-256 校验清单 / Also write a SHA-256 manifest"))
            .arg(value("exclude", "排除名称或压缩包中的路径，可重复 / Exclude a name or archive path glob, repeatable").action(ArgAction::Append))))
        .subcommand(Command::new("volumes").about("合并或重新分卷 ZIP、7z / Join or re-split ZIP or 7z volumes")
            .arg(archive()).arg(Arg::new("paths").num_args(0..).help("其他分卷 / Additional volume paths"))
            .arg(value("directory","已有输出目录 / Existing output directory").short('C'))
            .arg(value("volume-size","每卷大小，省略时合卷 / Part size, omit to join"))
            .arg(flag("source-password-stdin","从标准输入读取源密码 / Read the source password from stdin"))
            .arg(filename_encoding()))
        .subcommand(filters(output_options(Command::new("convert").about("转换压缩包格式或另存选中内容 / Convert archives or save selected entries")
            .arg(archive()).arg(Arg::new("paths").num_args(0..).help("输出文件，或使用 --to 时的其他源文件 / Output file, or more sources with --to"))
            .arg(value("to", "批量转换的目标扩展名，例如 7z / Batch output extension, for example 7z"))
            .arg(value("directory","输出目录 / Output directory").short('C').requires("to"))
            .arg(value("member","选中的文件或目录路径，可重复 / Exact file or directory path, repeatable").action(ArgAction::Append))
            .arg(value("entry-id","物理条目 ID / Physical entry ID").action(ArgAction::Append).value_parser(clap::value_parser!(u64)))
            .arg(flag("source-password-stdin","从标准输入读取源密码 / Read the source password from stdin").conflicts_with("password-stdin"))
            .arg(flag("allow-high-ratio","允许高压缩比，保留硬限制 / Allow high ratios within hard limits"))
            .arg(filename_encoding()).arg(pea_keyfile()).arg(conflict().default_value("rename")))))
        .subcommand(Command::new("add").arg(value("save-as","将分卷修改另存为新卷组，指定不含编号的文件名 / Save split edits as a new group, without a part number")).visible_alias("a").about("添加文件到压缩包 / Add files to an archive").arg(archive()).arg(inputs()).arg(stdin_name()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin")).arg(conflict().help("使用 --save-as 时，overwrite 可替换同名文件 / With --save-as, overwrite replaces matching files in the copy")).arg(value("into", "压缩包已有的目录 / Existing member directory").default_value("")))
        .subcommand(Command::new("test").visible_alias("t").about("测试压缩包 / Test an archive").arg(archive()).arg(filename_encoding()).arg(pea_keyfile()).arg(flag("password-stdin", "从标准输入读取密码 / Read password from stdin")))
        .subcommand(Command::new("gui").about("打开桌面版 / Open the desktop application").arg(Arg::new("archives").num_args(0..)))
        .subcommand(Command::new("setup").about("显式安装或移除用户级命令入口 / Register or remove the user command")
            .arg(flag("remove", "移除本工具创建的命令入口 / Remove an owned registration"))
            .arg(value("bin-dir", "用户命令目录 / User command directory"))
            .arg(value("install-dir", "独立 CLI 管理目录 / Managed CLI installation directory")))
        .subcommand(Command::new("update").about("检查、下载或更新当前安装 / Update the current installation")
            .arg(flag("check", "仅检查 / Check only").conflicts_with_all(["download", "status"]))
            .arg(flag("download", "仅下载并验证 / Download and verify").conflicts_with("status"))
            .arg(flag("status", "查询实际安装回执 / Read installation receipt"))
            .arg(flag("yes", "确认本次更新，不替代系统授权 / Confirm this update"))
            .arg(value("output", "已验证包的保存目录，仅下载时使用 / Directory for verified downloads, download only").requires("download"))
            .arg(value("proxy", "无凭据的 HTTP/SOCKS5 代理 / Credential-free proxy").conflicts_with("no-proxy"))
            .arg(flag("no-proxy", "直连 / Direct connection"))
            .arg(value("mirror", "HTTPS 镜像前缀 / HTTPS mirror prefix")))
        .after_help(if chinese { "示例：\n  xdzip list archive.zip\n  xdzip extract archive.zip docs/ -C output\n  xdzip convert archive.zip backup.7z --member docs/\n  xdzip create backup.7z docs/ --level normal\n  xdzip add backup.zip notes.txt\n  xdzip test archive.zip --json\n  xdzip list archive.zip --include \"*.txt\" --jsonl\n  xdzip extract - docs/note.txt --stdout\n  xdzip rename backup.zip old.txt new.txt\n  xdzip delete backup.zip old.txt\n  xdzip batch jobs.jsonl\n  xdzip update --check" } else { "Examples:\n  xdzip list archive.zip\n  xdzip extract archive.zip docs/ -C output\n  xdzip convert archive.zip backup.7z --member docs/\n  xdzip create backup.7z docs/ --level normal\n  xdzip add backup.zip notes.txt\n  xdzip test archive.zip --json\n  xdzip list archive.zip --include \"*.txt\" --jsonl\n  xdzip extract - docs/note.txt --stdout\n  xdzip rename backup.zip old.txt new.txt\n  xdzip delete backup.zip old.txt\n  xdzip batch jobs.jsonl\n  xdzip update --check" });
    localize(command, chinese)
}

fn output_options(command: Command) -> Command {
    command
        .arg(value(
            "method",
            "压缩方法，例如 ZIP 的 zstd / Compression method, e.g. zstd for ZIP",
        ))
        .arg(
            value("level", "压缩级别 / Compression level")
                .value_parser(["store", "fast", "normal", "best"])
                .default_value("normal"),
        )
        .arg(flag("encrypt", "加密文件内容 / Encrypt contents"))
        .arg(flag("encrypt-names", "7z 文件名加密 / Encrypt 7z filenames").requires("encrypt"))
        .arg(flag("solid", "7z 固实压缩 / Solid 7z archive"))
        .arg(
            flag(
                "password-stdin",
                "从标准输入读取密码 / Read password from stdin",
            )
            .requires("encrypt"),
        )
        .arg(value(
            "volume-size",
            "分卷字节数，可用 KiB/MiB/GiB / Volume size",
        ))
}

fn localize(command: Command, chinese: bool) -> Command {
    let command = command
        .mut_args(|arg| {
            let help = arg.get_help().map(ToString::to_string);
            if let Some(help) = help.and_then(|s| {
                s.split_once(" / ").map(|(zh, en)| {
                    if chinese {
                        zh.to_owned()
                    } else {
                        en.to_owned()
                    }
                })
            }) {
                arg.help(help)
            } else {
                arg
            }
        })
        .mut_subcommands(|sub| {
            let about = sub.get_about().map(ToString::to_string);
            let sub = if let Some(about) = about.and_then(|s| {
                s.split_once(" / ").map(|(zh, en)| {
                    if chinese {
                        zh.to_owned()
                    } else {
                        en.to_owned()
                    }
                })
            }) {
                sub.about(about)
            } else {
                sub
            };
            localize(sub, chinese)
        });
    if chinese {
        command
            .help_template("{about-with-newline}\n用法：{usage}\n\n{all-args}{after-help}")
            .next_help_heading("选项")
    } else {
        command
    }
}
