//! Qt-independent command-line host for the shared archive task runtime.
mod args;
mod sfx;

/// Enter the standalone owned SFX host, without invoking the normal CLI or updater.
pub fn run_sfx() -> i32 {
    sfx::run()
}
mod desktop;
mod installation;
mod output;
mod pipeline;
mod reports;
mod runtime;
mod selection;
mod system;
mod terminal;
mod update;
use clap::ArgMatches;
use output::{Failure, Response, Result};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use xdzip_runtime::{
    creation,
    extraction::{self, ConflictPolicy},
    service::Command,
};

fn strings(matches: &ArgMatches, name: &str) -> Vec<String> {
    matches
        .get_many::<String>(name)
        .map(|v| v.cloned().collect())
        .unwrap_or_default()
}
pub(crate) fn absolute(path: impl AsRef<Path>) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    if path.to_str().is_none() {
        return Err(Failure::usage("non_utf8_path"));
    }
    Ok(path)
}
fn path_text(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Failure::usage("non_utf8_path"))
}
fn policy(matches: &ArgMatches) -> ConflictPolicy {
    match matches.get_one::<String>("conflict").map(String::as_str) {
        Some("skip") => ConflictPolicy::Skip,
        Some("rename") => ConflictPolicy::Rename,
        Some("overwrite") => ConflictPolicy::Overwrite,
        _ => ConflictPolicy::Ask,
    }
}
fn volume(value: Option<&String>) -> Result<u64> {
    let Some(value) = value else {
        return Ok(0);
    };
    let (digits, multiplier) = if let Some(n) = value.strip_suffix("GiB") {
        (n, 1024u64.pow(3))
    } else if let Some(n) = value.strip_suffix("MiB") {
        (n, 1024u64.pow(2))
    } else if let Some(n) = value.strip_suffix("KiB") {
        (n, 1024)
    } else {
        (value.as_str(), 1)
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(multiplier))
        .filter(|n| *n > 0 && *n <= 24 * 1024u64.pow(3))
        .ok_or_else(|| Failure::usage("invalid_volume_size"))
}
/// Create only user-requested missing directories through the existing safe grant.
pub(crate) fn ensure_directory(path: &Path) -> Result<PathBuf> {
    Ok(ensure_directory_grant(path)?.display_path().to_path_buf())
}

fn existing_parent(path: &Path, redirects: bool) -> Result<(PathBuf, Vec<std::ffi::OsString>)> {
    let mut base = absolute(path)?;
    let mut missing = vec![];
    loop {
        match std::fs::symlink_metadata(&base) {
            Ok(metadata) if metadata.is_dir() && !metadata.is_symlink() => break,
            Ok(metadata) if redirects && metadata.is_symlink() => break,
            Ok(_) if redirects => return Err("destination_type".into()),
            Ok(_) => return Err("unsafe_target".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(base.file_name().ok_or("unsafe_target")?.to_owned());
                if !base.pop() {
                    return Err("unsafe_target".into());
                }
            }
            Err(error) if redirects && error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err("destination_access_denied".into());
            }
            Err(_) => return Err("output_io".into()),
        }
    }
    Ok((base, missing))
}

fn ensure_directory_grant(path: &Path) -> Result<std::sync::Arc<xdzip_io::Grant>> {
    let (base, missing) = existing_parent(path, false)?;
    // Parent aliases are handled by Grant's native authorization. Missing child
    // components never use create_dir_all or follow pre-existing links.
    let mut grant =
        xdzip_io::Grant::for_creation(&base).map_err(|_| Failure::new("unsafe_target"))?;
    for component in missing.iter().rev() {
        let component = component.to_str().ok_or("non_utf8_path")?;
        let name = xdzip_domain::path::PortablePath::parse(component).ok_or("unsafe_target")?;
        grant = grant
            .subdirectory(&name)
            .map_err(|_| Failure::new("unsafe_target"))?;
    }
    Ok(grant)
}

fn extraction_target(path: &Path) -> Result<xdzip_io::ExtractionTarget> {
    let (base, missing) = existing_parent(path, cfg!(windows))?;
    let mut target =
        xdzip_io::ExtractionTarget::open(&base, &[]).map_err(xdzip_io::OutputError::code)?;
    for component in missing.iter().rev() {
        let name = component.to_str().ok_or("non_utf8_path")?;
        let name = xdzip_domain::path::PortablePath::parse(name).ok_or("unsafe_target")?;
        target = target
            .create_requested_child(&name)
            .map_err(xdzip_io::OutputError::code)?;
    }
    Ok(target)
}

fn output_options(
    archive: &Path,
    matches: &ArgMatches,
    interactive: bool,
    chinese: bool,
) -> Result<creation::Options> {
    let password_stdin = matches.get_flag("password-stdin");
    let name_lower = archive
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid_archive_name")?
        .to_lowercase();
    let format = xdzip_codec_api::registry::creation_format(&name_lower)
        .ok_or_else(|| Failure::usage("unsupported_format"))?;
    let seven = format == xdzip_codec_api::Format::SevenZip;
    if xdzip_codec_api::registry::is_sfx_creation(&name_lower)
        && (matches.get_flag("encrypt") || matches.get_one::<String>("volume-size").is_some())
    {
        return Err(Failure::usage("unsupported_options"));
    }
    let tar = format == xdzip_codec_api::Format::Tar;
    let declaration = format.descriptor();
    let stored = declaration.creation_method(0).is_some();
    let zero_level = declaration.creation_levels.contains(&0);
    if (matches.get_flag("solid") || matches.get_flag("encrypt-names")) && !seven {
        return Err(Failure::usage("unsupported_options"));
    }
    if (format.descriptor().write_encryption.is_empty() && matches.get_flag("encrypt"))
        || (format.descriptor().write_volumes.is_empty()
            && matches.get_one::<String>("volume-size").is_some())
    {
        return Err(Failure::usage("unsupported_options"));
    }
    let mut password = None;
    if matches.get_flag("encrypt") {
        let mut secret = terminal::password(password_stdin, interactive, chinese)?;
        if !password_stdin {
            let second = terminal::line(
                if chinese {
                    "再次输入密码："
                } else {
                    "Confirm password: "
                },
                true,
                128,
            )?;
            if *second != *secret {
                return Err("password_mismatch".into());
            }
        }
        password =
            Some(creation::Password::new(std::mem::take(&mut *secret)).map_err(Failure::from)?);
    }
    let level = matches.get_one::<String>("level").unwrap().as_str();
    if !stored && !zero_level && level == "store" {
        return Err(Failure::usage("unsupported_options"));
    }
    let method = if let Some(name) = matches.get_one::<String>("method") {
        let id = declaration
            .creation_method_id(name)
            .ok_or_else(|| Failure::usage("unsupported_options"))?;
        if (xdzip_codec_api::registry::is_sfx_creation(&name_lower) && !matches!(id, 0 | 8))
            || (level == "store" && id != 0 && !zero_level)
            || (id == 0
                && level != "store"
                && matches.value_source("level") == Some(clap::parser::ValueSource::CommandLine))
        {
            return Err(Failure::usage("unsupported_options"));
        }
        id
    } else if tar || level == "store" && stored {
        0
    } else {
        declaration
            .write_methods
            .iter()
            .find_map(|name| declaration.creation_method_id(name).filter(|id| *id != 0))
            .ok_or_else(|| Failure::usage("unsupported_options"))?
    };
    let numeric_level = if declaration.creation_levels == [0] {
        if level != "store"
            && matches.value_source("level") == Some(clap::parser::ValueSource::CommandLine)
        {
            return Err(Failure::usage("unsupported_options"));
        }
        0
    } else {
        match level {
            "fast" => 1,
            "best" => 9,
            "store" if zero_level => 0,
            _ => 6,
        }
    };
    // Creation's existing-parent requirement is intentional; extraction
    // alone creates its explicitly requested missing destination.
    let target = archive.parent().ok_or("invalid_archive_name")?;
    let filename = archive
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid_archive_name")?
        .to_owned();
    Ok(creation::Options {
        inputs: Vec::new(),
        exclusions: Default::default(),
        target: path_text(target)?,
        name: filename,
        method,
        level: numeric_level,
        conflict: policy(matches),
        sha256_manifest: matches
            .try_get_one::<bool>("sha256")
            .ok()
            .flatten()
            .copied()
            .unwrap_or(false),
        volume_bytes: volume(matches.get_one::<String>("volume-size"))?,
        solid: matches.get_flag("solid"),
        encrypt_headers: matches.get_flag("encrypt-names"),
        password,
    })
}

fn convert(
    command: &str,
    matches: &ArgMatches,
    interactive: bool,
    chinese: bool,
    first: PathBuf,
) -> Result<Response> {
    let volumes = command == "volumes";
    let rest = strings(matches, "paths");
    let mut pairs = Vec::new();
    if volumes {
        if rest.len() >= 1024 {
            return Err(Failure::usage("invalid_options"));
        }
        let dest = matches
            .get_one::<String>("directory")
            .map(absolute)
            .transpose()?;
        for source in std::iter::once(Ok(first)).chain(rest.into_iter().map(absolute)) {
            let source = source?;
            let parent = dest
                .as_deref()
                .or_else(|| source.parent())
                .ok_or("invalid_archive_name")?;
            pairs.push((source.clone(), parent.to_owned()));
        }
    } else if let Some(ext) = matches.get_one::<String>("to") {
        let ext = ext.trim_start_matches('.');
        if ext.is_empty()
            || !ext.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.')
            || rest.len() >= 32
        {
            return Err(Failure::usage("invalid_options"));
        }
        let dest = matches
            .get_one::<String>("directory")
            .map(absolute)
            .transpose()?;
        for source in std::iter::once(Ok(first)).chain(rest.into_iter().map(absolute)) {
            let source = source?;
            let stem = source.file_stem().ok_or("invalid_archive_name")?;
            let target = dest
                .as_deref()
                .or_else(|| source.parent())
                .ok_or("invalid_archive_name")?
                .join(format!("{}.{ext}", stem.to_str().ok_or("non_utf8_path")?));
            pairs.push((source, target));
        }
    } else if let [out] = rest.as_slice() {
        pairs.push((first, absolute(out)?));
    } else {
        return Err(Failure::usage("invalid_arguments"));
    }
    let batch = pairs.len() > 1;
    if batch
        && !volumes
        && (matches.contains_id("member")
            || matches.contains_id("entry-id")
            || !matches!(
                policy(matches),
                ConflictPolicy::Rename | ConflictPolicy::Skip
            ))
    {
        return Err(Failure::usage("unsupported_options"));
    }
    let settings = if volumes {
        None
    } else {
        Some(output_options(&pairs[0].1, matches, interactive, chinese)?)
    };
    let volume_bytes = volume(matches.get_one::<String>("volume-size"))?;
    let mut seen = std::collections::BTreeSet::new();
    let mut duplicates = 0;
    let source_secret = if matches.get_flag("source-password-stdin") {
        Some(terminal::password(true, interactive, chinese)?)
    } else {
        None
    };
    let mut outputs = Vec::new();
    let mut result = Response::success(command, serde_json::json!({}), String::new());
    if !volumes {
        let warning = if chinese {
            "转换仅保留普通文件和目录。注释、权限及时间精度可能丢失，原加密设置不会继承。"
        } else {
            "Only regular files and directories are converted. Comments, permissions and timestamp precision may be lost. Source encryption is not inherited."
        };
        result.warnings.push("metadata_may_change".into());
        result.text.push_str(warning);
    }
    // A newly created output must never turn a missing later argument into an input.
    let available: Vec<_> = pairs
        .iter()
        .map(|(path, _)| !batch || path.is_file())
        .collect();
    let mut completed = 0;
    for ((source, destination), available) in pairs.into_iter().zip(available) {
        let mut run = || -> Result<Option<Response>> {
            if !available {
                return Err("source_io".into());
            }
            let parent = if volumes {
                destination.as_path()
            } else {
                destination.parent().ok_or("invalid_archive_name")?
            };
            let target_identity = Some(
                xdzip_io::Grant::for_selected_creation(parent)
                    .map_err(xdzip_io::OutputError::code)?
                    .identity(),
            );
            let mut runtime = runtime::Runtime::new(interactive, chinese, false)?;
            runtime.secret = source_secret.clone();
            if !volumes && let Some(path) = matches.get_one::<PathBuf>("keyfile") {
                runtime.pea_keyfile = Some(extraction::PeaKeyfile::open(path)?);
            }
            runtime.open(
                path_text(&source)?,
                matches
                    .get_one::<String>("filename-encoding")
                    .map(String::as_str),
            )?;
            if !runtime.source_group.is_empty() && !seen.insert(runtime.source_group.clone()) {
                return Ok(None);
            }
            let Some(mut output) = settings.clone() else {
                if runtime.volume_name.is_empty() {
                    return Err("unsupported_feature".into());
                }
                let output = xdzip_runtime::creation::VolumeOutput {
                    target: path_text(parent)?,
                    name: runtime.volume_name.clone(),
                    volume_bytes,
                    target_identity,
                };
                return runtime
                    .task(
                        command,
                        Command::Volumes {
                            session: runtime.session,
                            output,
                        },
                    )
                    .map(Some);
            };
            output.name = destination
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or("invalid_archive_name")?
                .to_owned();
            if !runtime.volume_name.is_empty()
                && let Some(ext) = matches.get_one::<String>("to")
                && let Some((stem, _)) = runtime.volume_name.rsplit_once('.')
            {
                output.name = format!("{stem}.{}", ext.trim_start_matches('.'));
            }
            output.target = path_text(parent)?;
            let selected = runtime.output_selection(matches, "member")?;
            let selection = extraction::Options {
                target: output.target.clone(),
                all: selected.is_empty(),
                selected,
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: output.conflict,
                allow_high_ratio: matches.get_flag("allow-high-ratio"),
            };
            runtime
                .task(
                    command,
                    Command::Convert {
                        session: runtime.session,
                        selection,
                        output,
                        target_identity,
                    },
                )
                .map(Some)
        };
        let response = match run() {
            Ok(Some(response)) => response,
            Ok(None) => {
                duplicates += 1;
                continue;
            }
            Err(e) if !batch => return Err(e),
            Err(e) => Response::failure(command, e),
        };
        result.text.push_str(&format!(
            "\n{}  {}  {}",
            output::disk_path(&source.to_string_lossy()),
            output::disk_path(response.data["output"].as_str().unwrap_or_default()),
            if response.error_code.is_empty() {
                &response.text
            } else {
                &response.error_code
            }
        ));
        if !batch {
            return Ok(Response {
                text: result.text,
                warnings: result
                    .warnings
                    .into_iter()
                    .chain(response.warnings)
                    .collect(),
                ..response
            });
        }
        let cancelled = response.exit == 130;
        if response.exit != 0 {
            result.exit = response.exit;
            result.error_code = response.error_code.clone();
        } else {
            completed += 1;
        }
        outputs.push(serde_json::json!({"source":source,"result":response}));
        if cancelled {
            break;
        }
    }
    if result.exit != 0 {
        result.status = match (result.exit, completed) {
            (130, _) => "cancelled",
            (_, 0) => "failed",
            _ => "partial",
        }
        .into();
    }
    result.summary =
        serde_json::json!({"succeeded": completed, "failed": outputs.len() - completed});
    if duplicates > 0 {
        result.summary["duplicates"] = serde_json::json!(duplicates);
    }
    result.data = serde_json::json!({"results":outputs});
    Ok(result)
}

fn recover(matches: &ArgMatches, interactive: bool, chinese: bool) -> Result<Response> {
    let path = path_text(&absolute(
        matches
            .get_one::<String>("archive")
            .ok_or("invalid_arguments")?,
    )?)?;
    let directory = matches
        .get_one::<String>("directory")
        .map(|v| absolute(v).and_then(|v| path_text(&v)))
        .transpose()?
        .unwrap_or_default();
    let mut runtime = runtime::Runtime::new(interactive, chinese, false)?;
    let Some(xdzip_runtime::service::Payload::Recovery(bytes)) = runtime
        .call(Command::Recover {
            path,
            directory,
            expected: String::new(),
        })?
        .into_iter()
        .next()
    else {
        return Err("internal_error".into());
    };
    let data: serde_json::Value = serde_json::from_slice(&bytes)?;
    let rows = data["entries"].as_array().ok_or("invalid_json")?;
    let mut text = rows
        .iter()
        .map(|row| {
            format!(
                "{}  {}  {}  {}  {}",
                row["offset"]
                    .as_u64()
                    .map_or_else(|| "-".to_owned(), |v| v.to_string()),
                row["status"].as_str().unwrap_or_default(),
                row["name"],
                row["reason"].as_str().unwrap_or_default(),
                output::quoted_disk_path(row["output"].as_str().unwrap_or_default())
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    if data["directory"] != "" {
        text.push_str(&format!(
            "\n{}  {}",
            if chinese {
                "导出目录"
            } else {
                "Output directory"
            },
            output::quoted_disk_path(data["directory"].as_str().unwrap_or_default())
        ));
    }
    let summary = serde_json::json!({"verified":data["verified"],"unverified":data["unverified"],"failed":data["failed"],"exported":data["exported"],"write_failed":data["write_failed"]});
    let mut response = Response::success("recover", data, text);
    response.summary = summary;
    if response.summary["write_failed"] != 0 || response.summary["verified"] == 0 {
        response.exit = 1;
        response.error_code = if response.summary["write_failed"] != 0 {
            "output_io"
        } else {
            "integrity_error"
        }
        .into();
        response.status = "failed".into();
    }
    Ok(response)
}

fn hash(matches: &ArgMatches, interactive: bool, chinese: bool) -> Result<Response> {
    use xdzip_runtime::{hashing::Request, service::Payload};
    let path = |p: &String| absolute(p).and_then(|p| path_text(&p));
    let option = |key: &str| {
        matches
            .get_one::<String>(key)
            .map(path)
            .transpose()
            .map(Option::unwrap_or_default)
    };
    let mut req = Request {
        check: option("check")?,
        output: option("output")?,
        algorithm: matches
            .get_one::<String>("algorithm")
            .cloned()
            .unwrap_or_default(),
        inputs: strings(matches, "inputs")
            .iter()
            .map(path)
            .collect::<Result<Vec<_>>>()?,
        ..Request::default()
    };
    let mut runtime =
        runtime::Runtime::new(interactive, chinese, matches.get_flag("password-stdin"))?;
    if let Some(archive) = matches.get_one::<String>("archive") {
        if let Some(key) = matches.get_one::<PathBuf>("keyfile") {
            runtime.pea_keyfile = Some(extraction::PeaKeyfile::open(key)?);
        }
        if matches.get_flag("password-stdin") {
            runtime.secret = Some(terminal::password(true, interactive, chinese)?);
        }
        runtime.open(
            path(archive)?,
            matches
                .get_one::<String>("filename-encoding")
                .map(String::as_str),
        )?;
        req.session = Some(runtime.session);
        let members = strings(matches, "member");
        let ids: Vec<_> = matches
            .get_many::<u64>("entry-id")
            .into_iter()
            .flatten()
            .copied()
            .collect();
        if !members.is_empty() || !ids.is_empty() {
            req.selectors = runtime.select(members, ids, String::new())?.0;
            if req.selectors.is_empty() {
                return Err("no_matching_files".into());
            }
        }
    } else if (req.inputs.is_empty() && req.check.is_empty())
        || (!req.check.is_empty() && req.inputs.len() > 1)
    {
        return Err(Failure::usage("invalid_arguments"));
    }
    let local = req.session.is_none();
    let Some(Payload::Hash(bytes)) = runtime.call(Command::Hash(req))?.into_iter().next() else {
        return Err("internal_error".into());
    };
    let mut data: serde_json::Value = serde_json::from_slice(&bytes)?;
    let manifest = data
        .as_object_mut()
        .ok_or("invalid_json")?
        .remove("manifest")
        .ok_or("invalid_json")?;
    let rows = data["entries"].as_array().ok_or("invalid_json")?;
    let output = if data["verified"] == true {
        rows.iter()
            .map(|row| {
                let path = row["path"].as_str().unwrap_or_default();
                let path = if local {
                    output::disk_path(path)
                } else {
                    path.into()
                };
                format!("{}  {path}", row["status"].as_str().unwrap_or_default())
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        manifest
            .as_str()
            .ok_or("invalid_json")?
            .trim_end_matches('\n')
            .to_owned()
    };
    let summary = serde_json::json!({"files":rows.len(),"failed":data["failed"]});
    let mut response = Response::success("hash", data, output);
    response.summary = summary;
    if response.summary["failed"] != 0 {
        response.exit = 1;
        response.error_code = "checksum_mismatch".into();
        response.status = "failed".into();
    }
    Ok(response)
}

fn create(
    runtime: &mut runtime::Runtime,
    archive: &Path,
    matches: &ArgMatches,
    interactive: bool,
    chinese: bool,
    input: Option<&pipeline::Input>,
) -> Result<Response> {
    let exclusions = xdzip_domain::pattern::Exclusions::parse(
        matches
            .get_many::<String>("exclude")
            .into_iter()
            .flatten()
            .map(String::as_str),
    )
    .ok_or_else(|| Failure::usage("invalid_exclusion"))?;
    let inputs = strings(matches, "inputs")
        .into_iter()
        .map(|p| absolute(p).and_then(|p| path_text(&p)))
        .collect::<Result<Vec<_>>>()?;
    let mut output = output_options(archive, matches, interactive, chinese)?;
    output.inputs = inputs;
    if let Some(input) = input {
        output.inputs.push(path_text(&input.path)?)
    }
    output.exclusions = exclusions;
    let target = archive.parent().ok_or("invalid_archive_name")?;
    runtime.task(
        "create",
        Command::Create(
            output,
            Some(
                xdzip_io::Grant::for_selected_creation(target)
                    .map_err(xdzip_io::OutputError::code)?
                    .identity(),
            ),
        ),
    )
}
fn execute(name: &str, matches: &ArgMatches, interactive: bool, chinese: bool) -> Result<Response> {
    match name {
        "version" => {
            return Ok(Response::success(
                name,
                output::identity(),
                output::version_text(),
            ));
        }
        "recover" => return recover(matches, interactive, chinese),
        "hash" => return hash(matches, interactive, chinese),
        "setup" => return installation::setup(matches),
        "gui" => return desktop::launch(&strings(matches, "archives")),
        "update" => return update::run(matches, interactive, chinese),
        _ => {}
    }
    let archive_arg = matches
        .get_one::<String>("archive")
        .ok_or("invalid_options")?;
    let stdin_archive = archive_arg == "-"
        && matches!(
            name,
            "list" | "find" | "search" | "duplicates" | "analyze" | "test" | "extract"
        );
    let format = matches.try_get_one::<String>("format").ok().flatten();
    if (archive_arg == "-" && !stdin_archive && format.is_none())
        || (archive_arg != "-" && format.is_some())
    {
        return Err(Failure::usage("invalid_arguments"));
    }
    let mut archive = absolute(archive_arg)?;
    let mut baseline = None;
    let reverse = name == "diff" && archive.is_dir();
    if name == "diff" {
        let mut base = absolute(matches.get_one::<String>("base").ok_or("invalid_options")?)?;
        if reverse {
            if base.is_dir() || matches.contains_id("extract-to") {
                return Err(Failure::usage("invalid_arguments"));
            }
            std::mem::swap(&mut base, &mut archive);
        }
        baseline = Some(path_text(&base)?);
    }
    if matches!(name, "convert" | "volumes") {
        return convert(name, matches, interactive, chinese, archive);
    }
    let password_stdin = matches
        .try_get_one::<bool>("password-stdin")
        .ok()
        .flatten()
        .copied()
        .unwrap_or(false);
    if stdin_archive && password_stdin {
        return Err(Failure::usage("invalid_arguments"));
    }
    let input = if stdin_archive {
        Some(pipeline::Input::receive("stdin.bin")?)
    } else {
        matches
            .try_get_one::<String>("stdin-name")
            .ok()
            .flatten()
            .map(|s| pipeline::Input::receive(s))
            .transpose()?
    };
    if stdin_archive {
        archive = input.as_ref().ok_or("invalid_arguments")?.path.clone()
    }
    let mut runtime = runtime::Runtime::for_command(
        interactive,
        chinese,
        password_stdin,
        matches!(name, "list" | "test" | "analyze"),
    )?;
    if let Some(path) = matches.try_get_one::<PathBuf>("keyfile").ok().flatten() {
        runtime.pea_keyfile = Some(extraction::PeaKeyfile::open(path)?);
    }
    if name == "create" {
        if let Some(ext) = format {
            let leaf = format!("output.{ext}");
            return pipeline::output(&leaf, |dir| {
                create(
                    &mut runtime,
                    &dir.join(&leaf),
                    matches,
                    interactive,
                    chinese,
                    input.as_ref(),
                )
            });
        }
        return create(
            &mut runtime,
            &archive,
            matches,
            interactive,
            chinese,
            input.as_ref(),
        );
    }
    {
        let encoding = matches
            .try_get_one::<String>("filename-encoding")
            .ok()
            .flatten();
        // Content requests can encounter encrypted members after a successful
        // metadata open. Bind an explicitly supplied secret to the session.
        if password_stdin && matches!(name, "search" | "duplicates" | "sync") {
            runtime.secret = Some(terminal::password(true, interactive, chinese)?);
        }
        runtime.open(path_text(&archive)?, encoding.map(String::as_str))?;
        if runtime.format == "ARC" && password_stdin && matches!(name, "test" | "extract") {
            runtime.secret = Some(terminal::password(true, interactive, chinese)?);
            runtime.open(path_text(&archive)?, None)?;
        }
    }
    if let Some(path) = baseline {
        let output = matches.get_one::<String>("extract-to");
        let text = matches.get_flag("text");
        let mut report = runtime.diff(
            path,
            matches.get_flag("exact") || text || output.is_some(),
            text,
            reverse,
        )?;
        if let Some(target) = output
            && report.exit == 0
        {
            let ids = report.data["extract_ids"]
                .as_array()
                .ok_or("invalid_runtime_reply")?
                .iter()
                .map(|v| v.as_u64().ok_or("invalid_runtime_reply"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if !ids.is_empty() {
                let (selected, _) = runtime.select(Vec::new(), ids, String::new())?;
                if selected.is_empty() {
                    return Err("invalid_runtime_reply".into());
                }
                let path = absolute(target)?;
                let rules =
                    extraction::OutputRules::parse(extraction::WriteMode::All, 0, false, "")
                        .map_err(Failure::usage)?;
                let task = runtime.task(
                    "extract",
                    Command::Output {
                        session: runtime.session,
                        target_identity: Some(extraction_target(&path)?.identity()),
                        options: extraction::Options {
                            target: path_text(&path)?,
                            all: false,
                            selected,
                            directory: String::new(),
                            create_folder: false,
                            shell_layout: 0,
                            conflict: policy(matches),
                            allow_high_ratio: false,
                        },
                        rules,
                        preview: false,
                    },
                )?;
                report.summary["extraction"] = task.summary;
                report.text.push('\n');
                report.text.push_str(&task.text);
            }
        }
        return Ok(report);
    }
    match name {
        "search" => reports::search(&mut runtime, matches, archive_arg),
        "duplicates" | "sync" => reports::maintenance(&mut runtime, name, matches),
        "find" => runtime.find(
            matches.get_one::<String>("query").unwrap(),
            matches.get_one::<String>("in").unwrap(),
            matches.get_one::<u64>("offset").copied(),
            matches.get_one::<u64>("limit").copied(),
        ),
        "analyze" => runtime.analyze(),
        "list" => runtime.list(matches),
        "rename" | "delete" => runtime.edit(name, matches),
        "test" => runtime.task(
            name,
            Command::Check {
                session: runtime.session,
            },
        ),
        "extract" => {
            // Resolve before creating even the requested output directory.
            let selected = runtime.output_selection(matches, "members")?;
            if matches.get_flag("stdout") {
                return pipeline::extract(
                    &mut runtime,
                    selected,
                    matches.get_flag("allow-high-ratio"),
                );
            }
            let path = absolute(Path::new(matches.get_one::<String>("directory").unwrap()))?;
            let mode = if matches.get_flag("update-only") {
                extraction::WriteMode::Update
            } else if matches.get_flag("new-only") {
                extraction::WriteMode::New
            } else {
                extraction::WriteMode::All
            };
            let rules = extraction::OutputRules::parse(
                mode,
                matches
                    .get_one::<u8>("strip-components")
                    .copied()
                    .unwrap_or(0),
                matches.get_flag("flat"),
                &strings(matches, "exclude-type").join(","),
            )
            .map_err(Failure::usage)?;
            let preview = matches.get_flag("dry-run");
            let options = extraction::Options {
                target: path_text(&path)?,
                all: selected.is_empty(),
                selected,
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: policy(matches),
                allow_high_ratio: matches.get_flag("allow-high-ratio"),
            };
            let target_identity = if preview {
                None
            } else {
                Some(extraction_target(&path)?.identity())
            };
            let request = Command::Output {
                session: runtime.session,
                target_identity,
                options,
                rules,
                preview,
            };
            if preview {
                runtime.preview_output(request)
            } else {
                runtime.task(name, request)
            }
        }
        "add" => {
            let (_, directory) = runtime.select(
                vec![],
                vec![],
                matches.get_one::<String>("into").unwrap().clone(),
            )?;
            let mut inputs = strings(matches, "inputs")
                .into_iter()
                .map(|p| absolute(p).and_then(|p| path_text(&p)))
                .collect::<Result<Vec<_>>>()?;
            if let Some(input) = input.as_ref() {
                inputs.push(path_text(&input.path)?)
            }
            runtime.task(
                name,
                Command::Update {
                    session: runtime.session,
                    options: xdzip_runtime::updating::Options {
                        inputs,
                        directory,
                        conflict: policy(matches),
                    },
                },
            )
        }
        _ => Err(Failure::usage("unknown_command")),
    }
}

/// Run one CLI invocation and return its documented process exit code.
pub fn run() -> i32 {
    let arguments: Vec<OsString> = std::env::args_os().collect();
    let boundary = arguments
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(arguments.len());
    let options = &arguments[..boundary];
    let explicit_language = options.iter().find_map(|arg| {
        arg.to_str()
            .and_then(|value| value.strip_prefix("--language="))
            .map(|value| value == "zh-CN")
    });
    let chinese = explicit_language
        .or_else(|| {
            options
                .windows(2)
                .find(|p| p[0] == "--language")
                .map(|p| p[1] == "zh-CN")
        })
        .unwrap_or_else(|| {
            ["LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
                .is_some_and(|v| v.starts_with("zh"))
        });
    let json_mode = options.iter().any(|arg| arg == "--json");
    // A global switch preceding the subcommand bypasses clap's local conflicts.
    // Reject incompatible protocols before opening a source or emitting any bytes.
    let stream_requested = options
        .iter()
        .filter_map(|arg| arg.to_str())
        .any(|v| matches!(v, "--stdout" | "--jsonl" | "--format") || v.starts_with("--format="));
    if stream_requested && json_mode {
        return Response::failure("parse", Failure::usage("incompatible_output"))
            .emit(false, chinese);
    }
    let mut command = args::command(chinese);
    let matches = match command.clone().try_get_matches_from(arguments) {
        Ok(matches) => matches,
        Err(error) => {
            if error.kind() == clap::error::ErrorKind::DisplayHelp {
                print!("{error}");
                return 0;
            }
            if json_mode {
                return Response::failure("parse", Failure::usage("invalid_arguments"))
                    .emit(true, chinese);
            }
            eprint!("{error}");
            return 2;
        }
    };
    if matches.get_flag("version-json") {
        println!("{}", output::identity());
        return 0;
    }
    if matches.get_flag("version") {
        if matches.get_flag("json") {
            return Response::success("version", output::identity(), output::version_text())
                .emit(true, chinese);
        }
        println!("{}", output::version_text());
        return 0;
    }
    let Some((name, sub)) = matches.subcommand() else {
        let _ = command.print_long_help();
        println!();
        return 0;
    };
    if let Err(error) = terminal::install() {
        return Response::failure(name, error).emit(matches.get_flag("json"), chinese);
    }
    let streaming = pipeline::stream(name, sub);
    let interactive = !streaming
        && !pipeline::reads_stdin(sub)
        && name != "batch"
        && terminal::interactive()
        && !matches.get_flag("json")
        && !matches.get_flag("non-interactive");
    // A blocked stdout pipe still keeps this installed executable alive. Hold
    // occupancy through result emission; desktop handoff acknowledges promptly
    // and lets its existing installation barrier wait for this process to exit.
    let _usage = if name == "version" {
        None
    } else {
        match installation::Usage::acquire() {
            Ok(usage) => Some(usage),
            Err(error) => {
                return Response::failure(name, error).emit(matches.get_flag("json"), chinese);
            }
        }
    };
    if name == "batch" {
        if matches.get_flag("json") {
            return Response::failure(name, Failure::usage("invalid_arguments"))
                .emit(true, chinese);
        }
        return pipeline::batch(sub, chinese)
            .unwrap_or_else(|e| Response::failure(name, e).emit(false, chinese));
    }
    let result = execute(name, sub, interactive, chinese)
        .unwrap_or_else(|error| Response::failure(name, error));
    if streaming && reports::supports(name) && !result.data.is_null() {
        return reports::emit_lines(result)
            .unwrap_or_else(|error| Response::failure(name, error).emit(false, chinese));
    }
    if streaming && result.exit == 0 {
        return 0;
    }
    result.emit(matches.get_flag("json"), chinese)
}
