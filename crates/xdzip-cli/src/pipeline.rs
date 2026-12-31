//! Binary pipes never share stdout with diagnostics. Seekable archive engines
//! receive sealed private files, and output begins only after verification.
use super::*;
use std::io::{self, BufRead, Read, Write};
use xdzip_io::{OutputError, StreamDirectory};

fn copy(mut src: impl Read, mut dst: impl Write, limit: u64) -> Result<()> {
    let mut buf = vec![0u8; 128 * 1024];
    let mut remaining = limit;
    loop {
        if terminal::interrupted() {
            return Err("cancelled".into());
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        remaining = remaining.checked_sub(n as u64).ok_or("resource_limit")?;
        dst.write_all(&buf[..n])?;
    }
    dst.flush()?;
    Ok(())
}

pub struct Input {
    pub path: PathBuf,
    // Drop the sealed leaf before releasing its parent lease.
    _file: xdzip_io::Stage,
    _space: StreamDirectory,
}
impl Input {
    pub fn receive(name: &str) -> Result<Self> {
        if !xdzip_runtime::updating::valid_entry_name(name) {
            return Err(Failure::usage("entry_name_invalid"));
        }
        let space = StreamDirectory::new().map_err(OutputError::code)?;
        let path = space.path().map_err(OutputError::code)?.join(name);
        let mut file = space.named_file(name).map_err(OutputError::code)?;
        copy(io::stdin().lock(), &mut file, 24 * 1024 * 1024 * 1024)?;
        file.finish().map_err(OutputError::code)?;
        Ok(Self {
            path,
            _file: file,
            _space: space,
        })
    }
}

pub fn output(name: &str, task: impl FnOnce(&Path) -> Result<Response>) -> Result<Response> {
    if !xdzip_runtime::updating::valid_entry_name(name) {
        return Err("unsafe_name".into());
    }
    let space = StreamDirectory::new().map_err(OutputError::code)?;
    let root = space.path().map_err(OutputError::code)?;
    let response = task(&root)?;
    let mut stage = space.take_output(name).map_err(OutputError::code)?;
    if response.exit == 0 {
        let file = stage.verification_reader().map_err(OutputError::code)?;
        copy(file, io::stdout().lock(), u64::MAX)?;
    }
    drop(stage);
    space.cleanup().map_err(OutputError::code)?;
    Ok(response)
}

pub fn extract(
    runtime: &mut runtime::Runtime,
    selected: Vec<String>,
    allow_high_ratio: bool,
) -> Result<Response> {
    let [id] = selected.as_slice() else {
        return Err(Failure::usage("invalid_selection"));
    };
    let entry = runtime.physical(
        id.parse()
            .map_err(|_| Failure::usage("invalid_selection"))?,
    )?;
    if entry.directory || entry.link {
        return Err(Failure::usage("invalid_selection"));
    }
    let path = entry.path.ok_or("unsafe_name")?;
    let name = path.rsplit('/').next().ok_or("unsafe_name")?;
    output(name, |root| {
        let rules = extraction::OutputRules::parse(extraction::WriteMode::All, 0, true, "")
            .map_err(Failure::usage)?;
        runtime.task(
            "extract",
            Command::Output {
                session: runtime.session,
                preview: false,
                rules,
                target_identity: Some(extraction_target(root)?.identity()),
                options: extraction::Options {
                    target: path_text(root)?,
                    all: false,
                    selected,
                    directory: String::new(),
                    create_folder: false,
                    shell_layout: 0,
                    conflict: ConflictPolicy::Ask,
                    allow_high_ratio,
                },
            },
        )
    })
}

pub fn write_line(value: &impl serde::Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}
fn flag(args: &ArgMatches, name: &str) -> bool {
    args.try_get_one::<bool>(name)
        .ok()
        .flatten()
        .copied()
        .unwrap_or(false)
}
pub fn stream(name: &str, args: &ArgMatches) -> bool {
    flag(args, "stdout") || flag(args, "jsonl") || (name == "create" && args.contains_id("format"))
}
fn stdin_archive(args: &ArgMatches) -> bool {
    args.try_get_one::<String>("archive")
        .ok()
        .flatten()
        .is_some_and(|s| s == "-")
}
pub fn reads_stdin(args: &ArgMatches) -> bool {
    stdin_archive(args)
        || args
            .try_get_one::<String>("stdin-name")
            .ok()
            .flatten()
            .is_some()
}

fn one(line: &[u8], chinese: bool) -> Result<Response> {
    let argv: Vec<String> =
        serde_json::from_slice(line).map_err(|_| Failure::usage("invalid_json"))?;
    if argv.is_empty() || argv.len() > 4096 || argv.iter().any(|v| v.contains('\0')) {
        return Err(Failure::usage("invalid_arguments"));
    }
    let args = args::command(chinese)
        .try_get_matches_from(std::iter::once("xdzip".to_owned()).chain(argv))
        .map_err(|_| Failure::usage("invalid_arguments"))?;
    let (name, sub) = args
        .subcommand()
        .ok_or_else(|| Failure::usage("invalid_arguments"))?;
    // No shell, recursive dispatch, prompts, or nested consumers of the batch streams.
    if !(crate::reports::supports(name)
        || matches!(
            name,
            "list"
                | "test"
                | "extract"
                | "create"
                | "add"
                | "rename"
                | "delete"
                | "convert"
                | "volumes"
                | "recover"
                | "hash"
        ))
        || reads_stdin(sub)
        || stream(name, sub)
        || flag(sub, "password-stdin")
        || flag(sub, "source-password-stdin")
        || args.get_flag("version")
        || args.get_flag("version-json")
    {
        return Err(Failure::usage("invalid_batch_command"));
    }
    Ok(execute(name, sub, false, chinese).unwrap_or_else(|e| Response::failure(name, e)))
}
pub fn batch(args: &ArgMatches, chinese: bool) -> Result<i32> {
    let file = args.get_one::<String>("file").ok_or("invalid_arguments")?;
    let mut reader: Box<dyn BufRead> = if file == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(io::BufReader::new(xdzip_io::open_regular_nofollow(
            Path::new(file),
        )?))
    };
    let mut line = Vec::new();
    let mut exit = 0;
    let mut number = 0u64;
    loop {
        if terminal::interrupted() {
            return Ok(130);
        }
        line.clear();
        const MAX: usize = 1 << 20;
        let n = reader
            .by_ref()
            .take(MAX as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        number += 1;
        if n <= MAX && line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let response = if n > MAX {
            Err(Failure::usage("resource_limit"))
        } else {
            one(&line, chinese)
        }
        .unwrap_or_else(|e| Response::failure("parse", e));
        #[derive(serde::Serialize)]
        struct Record {
            line: u64,
            exit_code: i32,
            #[serde(flatten)]
            response: Response,
        }
        let code = response.exit;
        write_line(&Record {
            line: number,
            exit_code: code,
            response,
        })?;
        if code != 0 {
            if code == 130 || args.get_flag("fail-fast") || n > MAX {
                return Ok(code);
            }
            exit = 1;
        }
    }
    Ok(exit)
}
