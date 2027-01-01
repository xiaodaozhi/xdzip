//! Real creation/publication regressions; all inputs are owned temporary fixtures.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use xdzip_codec_api::{MetadataCodec, ScanLimits, payload::PayloadCodec};
static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn zip_aliases_use_content_validation_and_the_same_codec_limits() {
    let fixture = Fixture::new();
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/normal.zip"),
    )
    .unwrap();
    for suffix in ["xpi", "apk", "ipa", "cbz"] {
        let path = fixture.0.join(format!("sample.{suffix}"));
        std::fs::write(&path, &bytes).unwrap();
        let archive = crate::Archive::open(&path, &Cancellation::default()).unwrap();
        assert_eq!(archive.format, Format::Zip);
        assert!(!archive.rows.is_empty());
        std::fs::write(&path, b"invalid ZIP alias").unwrap();
        assert!(crate::Archive::open(&path, &Cancellation::default()).is_err());
    }
}

#[test]
fn gzip_empty_tar_precedence_requires_a_fully_zero_decoded_stream() {
    use std::io::Write;
    let fixture = Fixture::new();
    for (name, bytes, format, count) in [
        ("sample.tar.gz", vec![0; 1024], Format::TarGzip, 0),
        ("sample.tgz", vec![0; 1024], Format::TarGzip, 0),
        ("sample.unknown", vec![0; 1024], Format::TarGzip, 0),
        ("sample.gz", vec![0; 1024], Format::Gzip, 1),
        (
            "sample.tar.gz",
            [vec![0; 1024], vec![1]].concat(),
            Format::Gzip,
            1,
        ),
    ] {
        let path = fixture.0.join(name);
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&bytes).unwrap();
        std::fs::write(&path, encoder.finish().unwrap()).unwrap();
        let archive = crate::Archive::open(&path, &Cancellation::default()).unwrap();
        assert_eq!(archive.format, format);
        assert_eq!(archive.rows.len(), count);
    }
}

#[test]
fn single_file_creation_browsing_checking_and_extraction_preserve_bytes() {
    use std::io::Read;
    for (format, suffix, method) in [
        (Format::Gzip, "gz", 8),
        (Format::Xz, "xz", 32),
        (Format::Lz4, "lz4", 256),
        (Format::Zstd, "zst", 93),
    ] {
        for mode in 0..=2 {
            let empty = mode == 1;
            let fixture = Fixture::new();
            let input = fixture.0.join(if empty {
                "输入/empty.bin"
            } else {
                "输入/文件.txt"
            });
            if mode == 2 {
                std::fs::write(&input, vec![0; 4096]).unwrap();
            }
            let expected = std::fs::read(&input).unwrap();
            let mut job = fixture.job(method);
            job.options.inputs = vec![input.to_string_lossy().into_owned()];
            job.options.name = format!("重新命名.bin.{suffix}");
            assert!(job.options.bounded());
            let created = execute(job, &Control::default(), |_| {});
            assert_eq!(created.status, Status::Succeeded, "{}", created.error);
            let mut independent = Vec::new();
            let file = std::fs::File::open(&created.target).unwrap();
            if format == Format::Gzip {
                flate2::read::MultiGzDecoder::new(file)
                    .read_to_end(&mut independent)
                    .unwrap();
            } else if format == Format::Zstd {
                let packed = file.metadata().unwrap().len();
                xdzip_codec_stream::zstd::ZstdReader::new(file, packed, 128 << 20)
                    .unwrap()
                    .read_to_end(&mut independent)
                    .unwrap();
            } else if format == Format::Lz4 {
                let packed = file.metadata().unwrap().len();
                xdzip_codec_stream::lz4::Lz4Reader::new(file, packed, 128 << 20)
                    .unwrap()
                    .read_to_end(&mut independent)
                    .unwrap();
            } else {
                let packed = file.metadata().unwrap().len();
                xdzip_codec_stream::xz::XzReader::new(file, packed, 128 << 20)
                    .unwrap()
                    .read_to_end(&mut independent)
                    .unwrap();
            }
            assert_eq!(independent, expected);
            let cancel = Cancellation::default();
            let archive = crate::Archive::open(Path::new(&created.target), &cancel).unwrap();
            assert_eq!(archive.format, format);
            assert!(!archive.update_allowed);
            assert_eq!(archive.rows.len(), 1);
            assert_eq!(archive.rows[0].name_bytes(), "重新命名.bin".as_bytes());
            assert_eq!(archive.rows[0].size, expected.len() as u64);
            let mut checked = None;
            crate::checking::run(
                archive.check_job(&cancel).unwrap(),
                2,
                &Control::default(),
                &mut |s| checked = Some(s),
            );
            let checked = checked.unwrap();
            assert_eq!(checked.status, Status::Succeeded, "{}", checked.error);
            assert_eq!(checked.verified_files, 1);
            let target = fixture.0.join("extracted");
            std::fs::create_dir(&target).unwrap();
            let options = crate::extraction::Options {
                target: target.to_string_lossy().into_owned(),
                all: true,
                selected: vec![],
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: ConflictPolicy::Ask,
                allow_high_ratio: false,
            };
            let mut extracted = None;
            crate::extraction::run(
                archive.extraction_job(options, &cancel).unwrap(),
                3,
                &Control::default(),
                &mut |s| extracted = Some(s),
            );
            let extracted = extracted.unwrap();
            assert_eq!(extracted.status, Status::Succeeded, "{}", extracted.error);
            assert_eq!(
                std::fs::read(target.join("重新命名.bin")).unwrap(),
                expected
            );
        }
    }
}

#[test]
fn ordinary_stream_directories_or_multiple_inputs_never_publish_an_archive() {
    for (suffix, method) in [("gz", 8), ("xz", 32), ("lz4", 256), ("zst", 93)] {
        for multiple in [false, true] {
            let fixture = Fixture::new();
            let mut job = fixture.job(method);
            if multiple {
                job.options.inputs = vec![
                    fixture
                        .0
                        .join("输入/文件.txt")
                        .to_string_lossy()
                        .into_owned(),
                    fixture
                        .0
                        .join("输入/empty.bin")
                        .to_string_lossy()
                        .into_owned(),
                ];
            }
            job.options.name = format!("refused.{suffix}");
            let result = execute(job, &Control::default(), |_| {});
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.error, "unsupported_feature");
            assert!(!fixture.0.join(format!("output/refused.{suffix}")).exists());
        }
    }
}

struct Fixture(PathBuf);
#[test]
fn iso_creation_verifies_joliet_names_and_source_bytes_before_publication() {
    let f = Fixture::new();
    let mut job = f.job(260);
    job.options.name = "data.iso".into();
    job.options.level = 0;
    assert!(job.options.bounded());
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let contents = archive_contents(std::fs::read(&result.target).unwrap(), Format::Iso);
    assert_eq!(
        contents["输入/文件.txt"],
        std::fs::read(f.0.join("输入/文件.txt")).unwrap()
    );
    let archive =
        crate::Archive::open(Path::new(&result.target), &Cancellation::default()).unwrap();
    assert!(
        archive
            .rows
            .iter()
            .any(|row| row.directory && row.name_bytes() == "输入/空目录/".as_bytes())
    );
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
}

#[test]
fn iso_creation_refuses_unsupported_names_and_cancel_without_partial_output() {
    for cancel in [false, true] {
        let f = Fixture::new();
        std::fs::write(f.0.join("输入/emoji-😀.txt"), b"payload").unwrap();
        let mut job = f.job(260);
        job.options.name = "data.iso".into();
        job.options.level = 0;
        let control = Control::default();
        if cancel {
            control.cancel();
        }
        let result = execute(job, &control, |_| {});
        assert_eq!(
            result.status,
            if cancel {
                Status::Cancelled
            } else {
                Status::Failed
            }
        );
        assert_eq!(
            result.error,
            if cancel {
                "cancelled"
            } else {
                "entry_name_unrepresentable"
            }
        );
        assert_eq!(result.committed_files, 0);
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 0);
    }
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "xdzip-create-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(root.join("输入")).unwrap();
        std::fs::create_dir(root.join("输入/空目录")).unwrap();
        std::fs::write(
            root.join("输入/文件.txt"),
            "中文与 ZIP 互操作\n".repeat(1000),
        )
        .unwrap();
        std::fs::write(root.join("输入/empty.bin"), b"").unwrap();
        std::fs::create_dir(root.join("output")).unwrap();
        Self(root)
    }
    fn job(&self, method: u16) -> Job {
        Job {
            target_identity: None,
            input_selection: None,
            options: Options {
                exclusions: Default::default(),
                inputs: vec![self.0.join("输入").to_string_lossy().into_owned()],
                target: self.0.join("output").to_string_lossy().into_owned(),
                name: "archive.zip".into(),
                method,
                level: 6,
                conflict: ConflictPolicy::Ask,
                sha256_manifest: false,
                volume_bytes: 0,
                solid: false,
                encrypt_headers: false,
                password: None,
            },
        }
    }
    fn output(&self) -> PathBuf {
        self.0.join("output/archive.zip")
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn space_guard_rechecks_each_resume_and_fails_closed_without_a_receiver() {
    for (interactive, probes, expected, pauses) in [
        (
            true,
            vec![Some(0), Some(0), Some(u64::MAX)],
            Status::Succeeded,
            2,
        ),
        (false, vec![Some(0)], Status::Failed, 0),
        (true, vec![None], Status::Succeeded, 0),
    ] {
        let fixture = Fixture::new();
        let control = Control::interactive(interactive);
        let unknown = probes[0].is_none();
        crate::space_guard::TEST_FREE.with(|v| *v.borrow_mut() = probes.into());
        let mut events = Vec::new();
        run(fixture.job(8), 1, &control, &mut |s| events.push(s));
        let last = events.last().unwrap();
        assert_eq!(last.status, expected, "{}", last.error);
        assert_eq!(fixture.output().exists(), expected == Status::Succeeded);
        assert_eq!(
            events.iter().any(|s| s.error == "space_unavailable"),
            unknown
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| s.status == Status::Paused
                    && s.error == "space_low"
                    && s.written_bytes == 0)
                .count(),
            pauses
        );
        assert_eq!(last.error, if interactive { "" } else { "disk_full" });
    }
}

#[test]
fn creation_requires_the_checked_directory_identity() {
    let fixture = Fixture::new();
    let other = Fixture::new();
    for (checked, status) in [
        (other.0.join("output"), Status::Failed),
        (fixture.0.join("output"), Status::Succeeded),
    ] {
        let mut job = fixture.job(8);
        job.target_identity = Some(Grant::for_creation(&checked).unwrap().identity());
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, status, "{}", result.error);
        if status == Status::Failed {
            assert_eq!(result.error, "target_changed");
            assert_eq!(
                std::fs::read_dir(fixture.0.join("output")).unwrap().count(),
                0
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn creation_reports_the_actual_shared_directory_write_result() {
    let f = Fixture::new();
    let target = f.0.join("output");
    let acl = |action: &str, entry: &str| {
        assert!(
            std::process::Command::new("icacls")
                .arg(&target)
                .args([action, entry])
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    acl("/grant:r", "*S-1-1-0:(OI)(CI)(M)");
    // Allow staging, deny only the final file, then retry on the same checked directory.
    acl("/deny", "*S-1-1-0:(WD)");
    let identity = Grant::for_selected_creation(&target).unwrap().identity();
    let create = |name: &str, file: bool| {
        let mut job = f.job(8);
        job.target_identity = Some(identity);
        job.options.name = name.into();
        if file {
            job.options.inputs = vec![f.0.join("输入/文件.txt").to_string_lossy().into_owned()];
        }
        execute(job, &Control::default(), |_| {})
    };
    let denied = create("archive.zip", false);
    acl("/remove:d", "*S-1-1-0");
    assert_eq!(denied.status, Status::Failed);
    assert_eq!(denied.error, "destination_access_denied");
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    for (name, file) in [("archive.zip", false), ("file.zip", true)] {
        let saved = create(name, file);
        assert_eq!(saved.status, Status::Succeeded, "{}", saved.error);
        assert!(std::fs::metadata(target.join(name)).unwrap().len() > 0);
    }
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 2);
}

fn archive_contents(bytes: Vec<u8>, format: Format) -> std::collections::BTreeMap<String, Vec<u8>> {
    struct Bytes(Vec<u8>);
    impl DecodedSink for Bytes {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }
    let cancel = Cancellation::default();
    let mut reader = std::io::Cursor::new(bytes);
    let rows = codec(format)
        .scan(&mut reader, &cancel, crate::formats::limits(format))
        .unwrap();
    let mut decoder = codec(format)
        .open_payload(&mut reader, &rows, &cancel)
        .unwrap();
    let mut contents = std::collections::BTreeMap::new();
    for row in rows {
        let mut bytes = Bytes(vec![]);
        decoder.decode(&row, &mut bytes, &cancel).unwrap();
        if !row.directory {
            assert!(contents.insert(row.display_name, bytes.0).is_none());
        }
    }
    contents
}
fn execute(job: Job, control: &Control, mut hook: impl FnMut(&Snapshot)) -> Snapshot {
    let mut final_state = None;
    run(job, 1, control, &mut |s| {
        hook(&s);
        if s.status.terminal() {
            final_state = Some(s);
        }
    });
    final_state.unwrap()
}
#[test]
fn zip_writers_encode_real_archives_and_decode_every_record() {
    for method in [0, 8, 93] {
        let f = Fixture::new();
        let result = execute(f.job(method), &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        assert_eq!(result.committed_files, 2);
        assert_eq!(result.created_directories, 2);
        assert!(result.total_known && result.creating);
        assert!(!result.cleanup_warning);
        let mut reader = std::fs::File::open(f.output()).unwrap();
        let cancel = Cancellation::default();
        let rows = ZipCodec
            .scan(&mut reader, &cancel, ScanLimits::default())
            .unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().any(|r| r.raw_name == "输入/空目录/".as_bytes()));
        let mut decoder = ZipCodec.open_payload(&mut reader, &rows, &cancel).unwrap();
        for r in &rows {
            decoder
                .decode(
                    r,
                    &mut VerifySink {
                        work: &Cell::new(0),
                        bytes: 0,
                        limit: r.size,
                        cancel: &cancel,
                        expected: None,
                    },
                    &cancel,
                )
                .unwrap();
        }
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
    }
}
#[test]
fn aes_creation_authenticates_all_files_and_rejects_wrong_password() {
    for method in [0, 8] {
        let f = Fixture::new();
        let mut job = f.job(method);
        job.options.password = Some(Password::new("中文 password 123".into()).unwrap());
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        assert!(!result.external_reader);
        assert_eq!(result.output_parts, 1);
        let names = [
            ("输入", true, 0),
            ("输入/empty.bin", false, 0),
            (
                "输入/文件.txt",
                false,
                std::fs::metadata(f.0.join("输入/文件.txt")).unwrap().len(),
            ),
            ("输入/空目录", true, 0),
        ];
        // InputTree determines ordering, so reuse the frozen entries instead of
        // presuming a filesystem enumeration or ZIP central-directory order.
        let tree = InputTree::scan(&[f.0.join("输入")], vec![], &|| false).unwrap();
        assert_eq!(tree.entries().len(), names.len());
        let entries: Vec<_> = tree
            .entries()
            .iter()
            .map(|e| EncodeEntry {
                name: e.name.clone(),
                directory: e.directory,
                size: e.size,
                modified_unix: 0,
            })
            .collect();
        let cancel = Cancellation::default();
        assert!(
            ZipCodec
                .verify_encrypted(
                    std::fs::File::open(f.output()).unwrap(),
                    &entries,
                    "中文 password 123",
                    &cancel
                )
                .is_ok()
        );
        assert!(
            ZipCodec
                .verify_encrypted(
                    std::fs::File::open(f.output()).unwrap(),
                    &entries,
                    "wrong",
                    &cancel
                )
                .is_err()
        );
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
    }
}
#[test]
fn split_parts_reassemble_to_a_verified_zip_and_never_replace_old_parts() {
    let f = Fixture::new();
    let mut job = f.job(0);
    job.options.volume_bytes = 1024;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert!(result.output_parts > 1);
    let mut joined = Vec::new();
    for index in 1..=result.output_parts {
        let bytes = std::fs::read(f.0.join(format!("output/archive.zip.{index:03}"))).unwrap();
        assert!(bytes.len() <= 1024);
        if index < result.output_parts {
            assert_eq!(bytes.len(), 1024);
        }
        joined.extend(bytes);
    }
    assert_eq!(result.written_bytes, joined.len() as u64);
    let rows = ZipCodec
        .scan(
            &mut std::io::Cursor::new(joined),
            &Cancellation::default(),
            ScanLimits::default(),
        )
        .unwrap();
    assert_eq!(rows.len(), 4);
    assert!(!f.output().exists());
    let first = std::fs::read(f.0.join("output/archive.zip.001")).unwrap();
    let mut job = f.job(0);
    job.options.volume_bytes = 1024;
    job.options.conflict = ConflictPolicy::Rename;
    let again = execute(job, &Control::default(), |_| {});
    assert_eq!(again.status, Status::Succeeded, "{}", again.error);
    assert!(f.0.join("output/archive (2).zip.001").is_file());
    assert_eq!(
        std::fs::read(f.0.join("output/archive.zip.001")).unwrap(),
        first
    );
}
#[test]
fn tiny_volume_budget_and_invalid_secrets_fail_without_publication() {
    for value in ["", "a\nb", "\0", &"x".repeat(129)] {
        assert!(Password::new(value.into()).is_err());
    }
    let secret = Password::new("do not log me".into()).unwrap();
    assert_eq!(format!("{secret:?}"), "[REDACTED]");
    let f = Fixture::new();
    let mut job = f.job(0);
    job.options.volume_bytes = 1;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "resource_limit");
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 0);
}
#[test]
fn cancelling_a_conflict_preserves_the_old_archive_and_cleans_staging() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"keep old archive").unwrap();
    let control = Control::default();
    let result = execute(f.job(8), &control, |s| {
        if s.status == Status::Waiting {
            control.cancel();
        }
    });
    assert_eq!(result.status, Status::Cancelled);
    assert_eq!(result.committed_files, 0);
    assert_eq!(std::fs::read(f.output()).unwrap(), b"keep old archive");
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
}
#[test]
fn rename_and_overwrite_apply_to_one_complete_verified_archive() {
    for policy in [ConflictPolicy::Rename, ConflictPolicy::Overwrite] {
        let f = Fixture::new();
        std::fs::write(f.output(), b"old").unwrap();
        let mut job = f.job(8);
        job.options.conflict = policy;
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        if policy == ConflictPolicy::Rename {
            assert_eq!(std::fs::read(f.output()).unwrap(), b"old");
            assert!(f.0.join("output/archive (2).zip").is_file());
        } else {
            assert_ne!(std::fs::read(f.output()).unwrap(), b"old");
        }
    }
}
#[test]
fn output_inside_input_keeps_all_files_and_excludes_only_the_private_workspace() {
    let f = Fixture::new();
    let directory = f.0.join("输入");
    let output = directory.join("archive.zip");
    std::fs::write(&output, b"previous archive").unwrap();
    std::fs::write(directory.join(".xdzip-keep.txt"), b"ordinary input").unwrap();
    let mut job = f.job(8);
    job.options.target = directory.to_string_lossy().into_owned();
    let control = Control::default();
    let mut prompts = 0;
    let result = execute(job, &control, |s| {
        if s.status == Status::Waiting {
            prompts += 1;
            let prompt = s.prompt.as_ref().unwrap();
            assert!(!prompt.overwrite_allowed);
            assert!(control.decide(prompt.id, ConflictPolicy::Rename, false));
        }
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(prompts, 1);
    assert_eq!(result.committed_files, 4);
    assert_eq!(result.created_directories, 2);
    assert_eq!(std::fs::read(&output).unwrap(), b"previous archive");
    let contents = archive_contents(std::fs::read(&result.target).unwrap(), Format::Zip);
    assert_eq!(contents.len(), 4);
    assert_eq!(contents["输入/archive.zip"], b"previous archive");
    assert_eq!(contents["输入/.xdzip-keep.txt"], b"ordinary input");
    assert_eq!(contents["输入/empty.bin"], b"");
    assert_eq!(
        contents["输入/文件.txt"],
        std::fs::read(directory.join("文件.txt")).unwrap()
    );
    assert!(!contents.keys().any(|name| name.contains(".xdzip-work-")));
}

#[test]
fn explicitly_selected_output_reaches_rename_and_keeps_its_original_bytes_in_each_format() {
    for (extension, method, format) in [
        (".zip", 8, Format::Zip),
        (".tar", 0, Format::Tar),
        (".tar.gz", 8, Format::TarGzip),
        (".tgz", 8, Format::TarGzip),
    ] {
        for policy in [ConflictPolicy::Ask, ConflictPolicy::Rename] {
            let f = Fixture::new();
            let name = format!("archive{extension}");
            let output = f.0.join("output").join(&name);
            std::fs::write(&output, b"previous archive").unwrap();
            let mut job = f.job(method);
            job.options.name = name.clone();
            job.options.inputs = [
                f.0.join("输入/文件.txt"),
                f.0.join("输入/empty.bin"),
                output.clone(),
            ]
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
            job.options.conflict = policy;
            let control = Control::default();
            let mut prompts = 0;
            let result = execute(job, &control, |s| {
                if s.status == Status::Waiting {
                    prompts += 1;
                    let prompt = s.prompt.as_ref().unwrap();
                    assert!(!prompt.overwrite_allowed);
                    assert!(control.decide(prompt.id, ConflictPolicy::Rename, false));
                }
            });
            assert_eq!(result.status, Status::Succeeded, "{}", result.error);
            assert_eq!(prompts, u8::from(policy == ConflictPolicy::Ask));
            assert_eq!(result.committed_files, 3);
            assert_eq!(std::fs::read(&output).unwrap(), b"previous archive");
            assert_eq!(
                Path::new(&result.target),
                f.0.join("output").join(format!("archive (2){extension}"))
            );
            let contents = archive_contents(std::fs::read(&result.target).unwrap(), format);
            assert_eq!(contents.len(), 3);
            assert_eq!(contents[&name], b"previous archive");
            assert_eq!(
                contents["文件.txt"],
                std::fs::read(f.0.join("输入/文件.txt")).unwrap()
            );
            assert_eq!(contents["empty.bin"], b"");
        }
    }
}

#[test]
fn overwriting_an_input_is_rejected_even_when_a_prompt_reply_requests_it() {
    for (extension, method) in [(".zip", 8), (".tar", 0), (".tar.gz", 8)] {
        for ask in [false, true] {
            let f = Fixture::new();
            let output = f.0.join("output").join(format!("archive{extension}"));
            std::fs::write(&output, b"previous archive").unwrap();
            let mut job = f.job(method);
            job.options.name = format!("archive{extension}");
            job.options
                .inputs
                .push(output.to_string_lossy().into_owned());
            job.options.conflict = if ask {
                ConflictPolicy::Ask
            } else {
                ConflictPolicy::Overwrite
            };
            let control = Control::default();
            let mut prompts = 0;
            let result = execute(job, &control, |s| {
                if s.status == Status::Waiting {
                    prompts += 1;
                    let prompt = s.prompt.as_ref().unwrap();
                    assert!(!prompt.overwrite_allowed);
                    assert!(control.decide(prompt.id, ConflictPolicy::Overwrite, false));
                }
            });
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.error, "protected_source");
            assert_eq!(prompts, u8::from(ask));
            assert!(result.written_bytes > 0);
            assert_eq!(result.committed_files, 0);
            assert_eq!(std::fs::read(output).unwrap(), b"previous archive");
            assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
        }
    }
}

#[test]
fn output_case_and_unicode_aliases_reach_the_normal_conflict_guard() {
    for (input_name, output_name) in [
        ("ExactCase.zip", "exactcase.zip"),
        ("caf\u{e9}.zip", "cafe\u{301}.zip"),
    ] {
        for select_directory in [false, true] {
            let f = Fixture::new();
            let directory = f.0.join("输入");
            let source = directory.join(input_name);
            let output = directory.join(output_name);
            std::fs::write(&source, b"previous archive").unwrap();
            let same_entry = output.exists();
            let mut job = f.job(8);
            job.options.target = directory.to_string_lossy().into_owned();
            job.options.name = output_name.into();
            if !select_directory {
                job.options.inputs = [directory.join("文件.txt"), source.clone()]
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
            }
            let control = Control::default();
            let mut prompts = 0;
            let result = execute(job, &control, |s| {
                if s.status == Status::Waiting {
                    prompts += 1;
                    let prompt = s.prompt.as_ref().unwrap();
                    assert!(!prompt.overwrite_allowed);
                    assert!(control.decide(prompt.id, ConflictPolicy::Rename, false));
                }
            });
            assert_eq!(result.status, Status::Succeeded, "{}", result.error);
            assert_eq!(prompts, u8::from(same_entry));
            assert_eq!(result.committed_files, if select_directory { 3 } else { 2 });
            assert_eq!(std::fs::read(source).unwrap(), b"previous archive");
            let contents = archive_contents(std::fs::read(&result.target).unwrap(), Format::Zip);
            let prefix = if select_directory { "输入/" } else { "" };
            assert_eq!(
                contents[&format!("{prefix}{input_name}")],
                b"previous archive"
            );
            assert_eq!(
                contents[&format!("{prefix}文件.txt")],
                std::fs::read(directory.join("文件.txt")).unwrap()
            );
            if select_directory {
                assert_eq!(contents["输入/empty.bin"], b"");
            }
        }
    }
}

#[test]
fn distinct_case_sensitive_targets_are_not_mistaken_for_selected_input_aliases() {
    let f = Fixture::new();
    let source = f.0.join("output/ExactCase.zip");
    let output = f.0.join("output/exactcase.zip");
    std::fs::write(&source, b"selected source bytes").unwrap();
    let same_entry = output.exists();
    if !same_entry {
        std::fs::write(&output, b"unselected target bytes").unwrap();
    }
    let mut job = f.job(8);
    job.options.name = "exactcase.zip".into();
    job.options.inputs = vec![source.to_string_lossy().into_owned()];
    let control = Control::default();
    let mut prompts = 0;
    let result = execute(job, &control, |s| {
        if s.status == Status::Waiting {
            prompts += 1;
            let prompt = s.prompt.as_ref().unwrap();
            assert_eq!(prompt.overwrite_allowed, !same_entry);
            let decision = if same_entry {
                ConflictPolicy::Rename
            } else {
                ConflictPolicy::Overwrite
            };
            assert!(control.decide(prompt.id, decision, false));
        }
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(prompts, 1);
    assert_eq!(std::fs::read(source).unwrap(), b"selected source bytes");
    let contents = archive_contents(std::fs::read(result.target).unwrap(), Format::Zip);
    assert_eq!(contents.len(), 1);
    assert_eq!(contents["ExactCase.zip"], b"selected source bytes");
}

#[test]
fn directory_selection_aliases_keep_old_output_and_exclude_the_private_workspace() {
    let f = Fixture::new();
    let directory = f.0.join("CaseParent");
    std::fs::create_dir(&directory).unwrap();
    std::fs::write(directory.join("payload.txt"), b"ordinary input").unwrap();
    std::fs::write(directory.join("ExactCase.zip"), b"previous archive").unwrap();
    let alias = f.0.join("caseparent");
    let selected = if alias.is_dir() {
        alias
    } else {
        directory.clone()
    };
    let prefix = selected.file_name().unwrap().to_str().unwrap().to_owned();
    let mut job = f.job(8);
    job.options.inputs = vec![selected.to_string_lossy().into_owned()];
    job.options.target = directory.to_string_lossy().into_owned();
    job.options.name = "ExactCase.zip".into();
    job.options.conflict = ConflictPolicy::Rename;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(result.committed_files, 2);
    assert_eq!(
        std::fs::read(directory.join("ExactCase.zip")).unwrap(),
        b"previous archive"
    );
    let contents = archive_contents(std::fs::read(result.target).unwrap(), Format::Zip);
    assert_eq!(contents.len(), 2);
    assert_eq!(
        contents[&format!("{prefix}/payload.txt")],
        b"ordinary input"
    );
    assert_eq!(
        contents[&format!("{prefix}/ExactCase.zip")],
        b"previous archive"
    );
}

#[test]
fn selected_directory_and_explicit_output_are_deduplicated_without_excluding_the_file() {
    let f = Fixture::new();
    let directory = f.0.join("输入");
    let output = directory.join("archive.zip");
    std::fs::write(&output, b"previous archive").unwrap();
    let mut job = f.job(8);
    job.options.target = directory.to_string_lossy().into_owned();
    job.options
        .inputs
        .push(output.to_string_lossy().into_owned());
    job.options.conflict = ConflictPolicy::Rename;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(result.committed_files, 3);
    assert_eq!(std::fs::read(output).unwrap(), b"previous archive");
    let contents = archive_contents(std::fs::read(result.target).unwrap(), Format::Zip);
    assert_eq!(contents.len(), 3);
    assert_eq!(contents["输入/archive.zip"], b"previous archive");
}

#[test]
fn selecting_only_the_old_target_is_valid_input_and_can_rename_for_each_format() {
    for (extension, method, format) in [
        (".zip", 8, Format::Zip),
        (".tar", 0, Format::Tar),
        (".tar.gz", 8, Format::TarGzip),
    ] {
        let f = Fixture::new();
        let name = format!("archive{extension}");
        let output = f.0.join("output").join(&name);
        std::fs::write(&output, b"previous archive").unwrap();
        let mut job = f.job(method);
        job.options.name = name.clone();
        job.options.inputs = vec![output.to_string_lossy().into_owned()];
        let control = Control::default();
        let mut prompts = 0;
        let result = execute(job, &control, |s| {
            if s.status == Status::Waiting {
                prompts += 1;
                let prompt = s.prompt.as_ref().unwrap();
                assert!(!prompt.overwrite_allowed);
                assert!(control.decide(prompt.id, ConflictPolicy::Rename, false));
            }
        });
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        assert_eq!(prompts, 1);
        assert_eq!(result.committed_files, 1);
        assert_eq!(std::fs::read(output).unwrap(), b"previous archive");
        let contents = archive_contents(std::fs::read(result.target).unwrap(), format);
        assert_eq!(contents.len(), 1);
        assert_eq!(contents[&name], b"previous archive");
    }
}

#[test]
fn explicitly_selecting_an_identity_bound_workspace_is_still_rejected() {
    let f = Fixture::new();
    let root = Grant::for_creation(&f.0.join("output")).unwrap();
    let workspace = root.workspace(1).unwrap();
    let (path, identity) = workspace.input_exclusion();
    let result = InputTree::scan(
        std::slice::from_ref(&path),
        vec![(path.clone(), identity)],
        &|| false,
    );
    assert!(matches!(result, Err(xdzip_io::InputError::Unsafe)));
    let alias = path.with_file_name(path.file_name().unwrap().to_string_lossy().to_uppercase());
    if alias.is_dir() {
        assert!(matches!(
            InputTree::scan(&[alias], vec![(path, identity)], &|| false),
            Err(xdzip_io::InputError::Unsafe)
        ));
    }
    workspace.cleanup().unwrap();
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 0);
}

#[test]
fn declining_a_conflict_with_selected_output_keeps_every_input_and_cleans_staging() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"previous archive").unwrap();
    let mut job = f.job(8);
    job.options
        .inputs
        .push(f.output().to_string_lossy().into_owned());
    let control = Control::default();
    let mut prompts = 0;
    let result = execute(job, &control, |s| {
        if s.status == Status::Waiting {
            prompts += 1;
            assert!(!s.prompt.as_ref().unwrap().overwrite_allowed);
            control.cancel();
        }
    });
    assert_eq!(prompts, 1);
    assert_eq!(result.status, Status::Cancelled);
    assert_eq!(result.files, 3);
    assert!(result.written_bytes > 0);
    assert_eq!(std::fs::read(f.output()).unwrap(), b"previous archive");
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
}

#[test]
fn changing_a_selected_target_while_waiting_prevents_publishing_stale_input() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"previous archive").unwrap();
    let mut job = f.job(8);
    job.options.inputs = vec![f.output().to_string_lossy().into_owned()];
    let control = Control::default();
    let mut prompts = 0;
    let result = execute(job, &control, |s| {
        if s.status == Status::Waiting {
            prompts += 1;
            let prompt = s.prompt.as_ref().unwrap();
            assert!(!prompt.overwrite_allowed);
            std::fs::write(f.output(), b"new externally modified input bytes").unwrap();
            assert!(control.decide(prompt.id, ConflictPolicy::Rename, false));
        }
    });
    assert_eq!(prompts, 1);
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "source_changed");
    assert_eq!(result.committed_files, 0);
    assert_eq!(
        std::fs::read(f.output()).unwrap(),
        b"new externally modified input bytes"
    );
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
}

#[test]
fn selected_numbered_outputs_and_neighbor_names_all_remain_archive_inputs() {
    let f = Fixture::new();
    let names = [
        "archive.zip.001",
        "archive.zip.1024",
        "archive.zip.1025",
        "archive.zip",
    ];
    let mut expected = std::collections::BTreeMap::new();
    let mut job = f.job(0);
    for name in names {
        let path = f.0.join("output").join(name);
        let bytes = format!("previous bytes of {name}").into_bytes();
        std::fs::write(&path, &bytes).unwrap();
        expected.insert(name.to_owned(), bytes);
        job.options.inputs.push(path.to_string_lossy().into_owned());
    }
    expected.insert(
        "输入/文件.txt".into(),
        std::fs::read(f.0.join("输入/文件.txt")).unwrap(),
    );
    expected.insert("输入/empty.bin".into(), vec![]);
    job.options.volume_bytes = 1024;
    let control = Control::default();
    let mut prompts = 0;
    let result = execute(job, &control, |s| {
        if s.status == Status::Waiting {
            prompts += 1;
            let prompt = s.prompt.as_ref().unwrap();
            assert!(!prompt.overwrite_allowed);
            assert!(control.decide(prompt.id, ConflictPolicy::Rename, false));
        }
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(prompts, 1);
    assert_eq!(result.committed_files, 6);
    let mut joined = Vec::new();
    for index in 1..=result.output_parts {
        joined
            .extend(std::fs::read(f.0.join(format!("output/archive (2).zip.{index:03}"))).unwrap());
    }
    assert_eq!(archive_contents(joined, Format::Zip), expected);
    for name in names {
        assert_eq!(
            std::fs::read(f.0.join("output").join(name)).unwrap(),
            expected[name]
        );
    }
}

#[test]
fn split_group_rename_preserves_case_and_avoids_existing_tails() {
    let f = Fixture::new();
    let output = f.0.join("output");
    let name = "备份.ZIP";
    let old_names = ["备份.ZIP.003", "备份 (2).zip.004"];
    for old in old_names {
        std::fs::write(output.join(old), b"previous").unwrap();
    }
    let mut job = f.job(0);
    job.options.name = name.into();
    job.options.volume_bytes = 10_000_000;
    job.options.conflict = ConflictPolicy::Rename;
    let done = execute(job, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(Path::new(&done.target), output.join("备份 (3).ZIP.001"));
    assert!(crate::Archive::open(Path::new(&done.target), &Cancellation::default()).is_ok());
    for old in old_names {
        assert_eq!(std::fs::read(output.join(old)).unwrap(), b"previous");
    }
}

#[test]
fn foreign_tail_at_split_commit_rolls_back_only_our_parts() {
    let f = Fixture::new();
    let output = f.0.join("output");
    let mut job = f.job(0);
    job.options.volume_bytes = 10_000_000;
    let done = execute(job, &Control::default(), |s| {
        if s.status == Status::Committing {
            std::fs::write(output.join("archive.zip.003"), b"concurrent").unwrap();
        }
    });
    assert_eq!(done.status, Status::Failed);
    assert_eq!(done.output_parts, 0);
    assert!(!output.join("archive.zip.001").exists());
    assert_eq!(
        std::fs::read(output.join("archive.zip.003")).unwrap(),
        b"concurrent"
    );
}

#[test]
fn selected_volume_conflicts_allow_skip_and_still_reject_forced_overwrite() {
    for (policy, decision) in [
        (ConflictPolicy::Ask, ConflictPolicy::Skip),
        (ConflictPolicy::Ask, ConflictPolicy::Overwrite),
        (ConflictPolicy::Overwrite, ConflictPolicy::Overwrite),
    ] {
        let f = Fixture::new();
        let first = f.0.join("output/archive.zip.001");
        std::fs::write(&first, vec![5; 4096]).unwrap();
        let mut job = f.job(0);
        job.options.inputs = vec![first.to_string_lossy().into_owned()];
        job.options.volume_bytes = 1024;
        job.options.conflict = policy;
        let control = Control::default();
        let mut prompts = 0;
        let result = execute(job, &control, |s| {
            if s.status == Status::Waiting {
                prompts += 1;
                let prompt = s.prompt.as_ref().unwrap();
                assert!(!prompt.overwrite_allowed);
                assert!(control.decide(prompt.id, decision, false));
            }
        });
        assert_eq!(prompts, u8::from(policy == ConflictPolicy::Ask));
        if decision == ConflictPolicy::Skip {
            assert_eq!(result.status, Status::Succeeded);
            assert_eq!(result.skipped_files, 1);
            assert_eq!(result.output_parts, 0);
            assert!(result.target.is_empty());
        } else {
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.error, "split_overwrite_not_supported");
        }
        assert!(result.written_bytes > 0);
        assert_eq!(std::fs::read(first).unwrap(), vec![5; 4096]);
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
    }
}

#[test]
fn preserving_target_inputs_does_not_relax_directory_or_hard_link_target_guards() {
    let f = Fixture::new();
    std::fs::create_dir(f.output()).unwrap();
    let mut job = f.job(8);
    job.options
        .inputs
        .push(f.output().to_string_lossy().into_owned());
    assert_eq!(
        execute(job, &Control::default(), |_| {}).error,
        "unsafe_target"
    );
    std::fs::remove_dir(f.output()).unwrap();
    std::fs::write(f.output(), b"previous archive").unwrap();
    let alias = f.0.join("输入/output-alias.zip");
    std::fs::hard_link(f.output(), &alias).unwrap();
    let mut job = f.job(8);
    job.options
        .inputs
        .push(f.output().to_string_lossy().into_owned());
    job.options.conflict = ConflictPolicy::Overwrite;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "unsafe_target");
    assert_eq!(std::fs::read(f.output()).unwrap(), b"previous archive");
    assert_eq!(std::fs::read(alias).unwrap(), b"previous archive");
}

#[cfg(unix)]
#[test]
fn selected_output_parent_alias_reaches_rename_but_its_leaf_link_is_still_rejected() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"previous archive").unwrap();
    std::os::unix::fs::symlink(f.0.join("output"), f.0.join("alias")).unwrap();
    let mut job = f.job(8);
    job.options
        .inputs
        .push(f.0.join("alias/archive.zip").to_string_lossy().into_owned());
    job.options.conflict = ConflictPolicy::Rename;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(std::fs::read(f.output()).unwrap(), b"previous archive");
    let contents = archive_contents(std::fs::read(result.target).unwrap(), Format::Zip);
    assert_eq!(contents["archive.zip"], b"previous archive");
    std::fs::remove_file(f.output()).unwrap();
    std::os::unix::fs::symlink(f.0.join("输入/文件.txt"), f.output()).unwrap();
    let mut job = f.job(8);
    job.options
        .inputs
        .push(f.output().to_string_lossy().into_owned());
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "unsafe_input");
    assert!(std::fs::symlink_metadata(f.output()).unwrap().is_symlink());
}
#[test]
fn source_mutation_before_publication_keeps_existing_destination() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"keep").unwrap();
    let mut job = f.job(8);
    job.options.conflict = ConflictPolicy::Overwrite;
    let result = execute(job, &Control::default(), |s| {
        if s.status == Status::Verifying {
            std::fs::write(f.0.join("输入/文件.txt"), b"changed").unwrap();
        }
    });
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "source_changed");
    assert_eq!(std::fs::read(f.output()).unwrap(), b"keep");
}
#[test]
fn whole_archive_commit_wins_over_late_cancellation() {
    let f = Fixture::new();
    let control = Control::default();
    let result = execute(f.job(8), &control, |s| {
        if s.status == Status::Committing {
            control.cancel();
        }
    });
    assert_eq!(result.status, Status::Succeeded);
    assert!(f.output().is_file());
    assert!(!control.cancel());
}
#[test]
fn duplicate_selection_and_added_children_are_detected_without_recursive_rediscovery() {
    let f = Fixture::new();
    let dir = f.0.join("输入");
    let tree = InputTree::scan(
        &[dir.clone(), dir.join("文件.txt"), dir.clone()],
        vec![],
        &|| false,
    )
    .unwrap();
    assert_eq!(tree.entries().len(), 4);
    std::fs::write(dir.join("added.txt"), b"new").unwrap();
    assert_eq!(tree.validate(&|| false), Err(xdzip_io::InputError::Changed));
}
#[test]
fn duplicate_archive_names_and_link_inputs_fail_before_publication() {
    let f = Fixture::new();
    let first = f.0.join("first");
    let second = f.0.join("second");
    std::fs::create_dir(&first).unwrap();
    std::fs::create_dir(&second).unwrap();
    let first = first.join("same.txt");
    let second = second.join("same.txt");
    std::fs::write(&first, b"first").unwrap();
    std::fs::write(&second, b"second").unwrap();
    std::fs::write(f.output(), b"existing archive").unwrap();
    let mut job = f.job(8);
    job.options.inputs = vec![
        first.to_string_lossy().into_owned(),
        second.to_string_lossy().into_owned(),
    ];
    job.options.conflict = ConflictPolicy::Overwrite;
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "input_collision");
    assert_eq!(result.committed_files, 0);
    assert_eq!(std::fs::read(f.output()).unwrap(), b"existing archive");
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.0.join("输入/文件.txt"), f.0.join("link")).unwrap();
        let mut job = f.job(8);
        job.options.inputs = vec![f.0.join("link").to_string_lossy().into_owned()];
        assert_eq!(
            execute(job, &Control::default(), |_| {}).error,
            "unsafe_input"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn native_archive_names_round_trip_and_report_only_output_renames() {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;

    fn read_tree(root: &Path) -> (BTreeSet<String>, BTreeMap<String, Vec<u8>>) {
        let mut directories = BTreeSet::new();
        let mut files = BTreeMap::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(directory) = pending.pop() {
            for entry in fs::read_dir(directory).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    directories.insert(name);
                    pending.push(path);
                } else {
                    assert!(kind.is_file(), "{path:?}");
                    files.insert(name, fs::read(path).unwrap());
                }
            }
        }
        (directories, files)
    }

    let fixture = Fixture::new();
    let shared = [
        ("Case.txt", b"upper".as_slice()),
        ("case.txt", b"lower"),
        ("café.txt", b"composed"),
        ("cafe\u{301}.txt", b"decomposed"),
        ("Docs/upper.txt", b"first branch"),
        ("docs/lower.txt", b"second branch"),
        ("Résumé/a.txt", b"third branch"),
        ("Re\u{301}sume\u{301}/b.txt", b"fourth branch"),
        ("Album<|>/\"label\".txt", b"permitted punctuation"),
    ];
    let extra = [
        ("rating?.txt", b"question".as_slice()),
        ("rating*.txt", b"asterisk"),
        ("emoji-😀.txt", b"supplementary"),
    ];
    let formats = [
        ("zip", 8, 6),
        ("7z", 32, 6),
        ("tar", 0, 6),
        ("tar.gz", 8, 6),
        ("tar.xz", 32, 6),
        ("tar.lz4", 256, 6),
        ("tar.zst", 93, 6),
        ("lzh", 259, 6),
        ("iso", 260, 0),
    ];
    let expected_renames = BTreeMap::from([
        ("Case.txt", "Case (1).txt"),
        ("Docs", "Docs (1)"),
        ("Docs/upper.txt", "Docs (1)/upper.txt"),
    ]);

    for (extension, method, level) in formats {
        let source = fixture.0.join(format!("source-{extension}"));
        fs::create_dir(&source).unwrap();
        fs::create_dir(source.join("Empty")).unwrap();
        let mut expected_files = BTreeMap::new();
        let mut expected_dirs = BTreeSet::from([String::from("Empty")]);
        for &(name, payload) in shared
            .iter()
            .chain(extra.iter().filter(|_| extension != "iso"))
        {
            if let Some((parent, _)) = name.rsplit_once('/') {
                fs::create_dir_all(source.join(parent)).unwrap();
                expected_dirs.insert(parent.to_owned());
            }
            fs::write(source.join(name), payload).unwrap();
            expected_files.insert(name.to_owned(), payload.to_vec());
        }
        let mut job = fixture.job(method);
        job.options.inputs = fs::read_dir(&source)
            .unwrap()
            .map(|entry| entry.unwrap().path().to_str().unwrap().to_owned())
            .collect();
        job.options.name = format!("round-trip.{extension}");
        job.options.level = level;
        assert!(job.options.bounded(), "{extension}");
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        let cancel = Cancellation::default();
        let archive = crate::Archive::open(Path::new(&result.target), &cancel).unwrap();
        let expected_names: BTreeSet<_> = expected_files
            .keys()
            .cloned()
            .chain(expected_dirs.iter().map(|name| format!("{name}/")))
            .collect();
        let names: BTreeSet<_> = archive
            .rows
            .iter()
            .map(|row| std::str::from_utf8(row.name_bytes()).unwrap().to_owned())
            .collect();
        assert_eq!(archive.rows.len(), expected_names.len(), "{extension}");
        assert_eq!(names, expected_names, "{extension}");

        for occupied in [false, true] {
            let destination = fixture.0.join(format!("extract-{extension}-{occupied}"));
            fs::create_dir(&destination).unwrap();
            let mut files = expected_files.clone();
            let mut directories = expected_dirs.clone();
            if occupied {
                fs::write(destination.join("Case.txt"), b"existing file").unwrap();
                fs::create_dir(destination.join("Docs")).unwrap();
                fs::write(destination.join("Docs/old.txt"), b"existing tree").unwrap();
                for (&original, &output) in &expected_renames {
                    if let Some(content) = files.remove(original) {
                        files.insert(output.to_owned(), content);
                    } else {
                        assert!(directories.remove(original));
                        directories.insert(output.to_owned());
                    }
                }
                files.insert("Case.txt".into(), b"existing file".to_vec());
                files.insert("Docs/old.txt".into(), b"existing tree".to_vec());
                directories.insert("Docs".into());
            }
            let options = crate::extraction::Options {
                target: destination.to_str().unwrap().to_owned(),
                all: true,
                selected: vec![],
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: ConflictPolicy::Rename,
                allow_high_ratio: false,
            };
            let mut final_state = None;
            crate::extraction::run(
                archive.extraction_job(options, &cancel).unwrap(),
                1,
                &Control::default(),
                &mut |snapshot| final_state = Some(snapshot),
            );
            let final_state = final_state.unwrap();
            assert_eq!(
                final_state.status,
                Status::Succeeded,
                "{extension}: {}",
                final_state.error
            );
            assert_eq!(final_state.committed_files, expected_files.len() as u64);
            assert_eq!(final_state.skipped_files, 0);
            assert_eq!(final_state.omitted_details, 0);
            let mut mappings: Vec<_> = final_state
                .details
                .iter()
                .filter_map(|item| Some((item.original_name.as_deref()?, item.name.as_str())))
                .collect();
            mappings.sort_unstable();
            let expected: Vec<_> = if occupied {
                expected_renames
                    .iter()
                    .map(|(original, output)| (*original, *output))
                    .collect()
            } else {
                vec![]
            };
            assert_eq!(mappings, expected, "{extension}");
            assert_eq!(read_tree(&destination), (directories, files), "{extension}");
        }
    }
}

#[test]
fn cancellation_during_encoding_never_publishes_a_partial_archive() {
    for (suffix, method) in [
        ("zip", 8),
        ("zip", 93),
        ("bz2", 12),
        ("tar.bz2", 12),
        ("br", 258),
        ("tar.br", 258),
    ] {
        let f = Fixture::new();
        let input = f.0.join("输入/large.bin");
        let file = std::fs::File::create(&input).unwrap();
        file.set_len(64 * 1024 * 1024).unwrap();
        let mut job = f.job(method);
        job.options.name = format!("archive.{suffix}");
        job.options.inputs = vec![input.to_string_lossy().into_owned()];
        let output = f.0.join("output").join(&job.options.name);
        std::fs::write(&output, b"keep").unwrap();
        job.options.conflict = ConflictPolicy::Overwrite;
        let control = Control::default();
        let result = execute(job, &control, |s| {
            if s.status == Status::Running && s.decoded_bytes > 0 {
                control.cancel();
            }
        });
        assert_eq!(result.status, Status::Cancelled);
        assert_eq!(result.committed_files, 0);
        assert_eq!(std::fs::read(output).unwrap(), b"keep");
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
    }
}

#[test]
fn corruption_of_staged_bytes_is_rejected_before_publication() {
    use std::io::{Seek, SeekFrom, Write};
    let f = Fixture::new();
    std::fs::write(f.output(), b"keep").unwrap();
    let mut job = f.job(0);
    job.options.conflict = ConflictPolicy::Overwrite;
    let result = execute(job, &Control::default(), |s| {
        if s.status == Status::Verifying {
            let workspace = std::fs::read_dir(f.0.join("output"))
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| p.is_dir())
                .unwrap();
            let stage = std::fs::read_dir(workspace)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| p.extension().is_some_and(|ext| ext == "part"))
                .unwrap();
            let mut file = std::fs::OpenOptions::new().write(true).open(stage).unwrap();
            file.seek(SeekFrom::Start(0)).unwrap();
            file.write_all(b"BROKEN").unwrap();
        }
    });
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "integrity_error");
    assert_eq!(std::fs::read(f.output()).unwrap(), b"keep");
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn parent_aliases_match_private_workspace_exclusion_without_following_leaf_links() {
    let f = Fixture::new();
    std::os::unix::fs::symlink(&f.0, f.0.join("alias")).unwrap();
    let mut job = f.job(8);
    job.options.inputs = vec![f.0.join("alias/输入").to_string_lossy().into()];
    job.options.target = f.0.join("输入").to_string_lossy().into();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(result.created_directories, 2);
    assert_eq!(result.committed_files, 2);
    // The selected leaf itself is still a link and must be rejected.
    let mut job = f.job(8);
    job.options.inputs = vec![f.0.join("alias").to_string_lossy().into()];
    assert_eq!(
        execute(job, &Control::default(), |_| {}).error,
        "unsafe_input"
    );
}

#[test]
fn changed_destination_is_not_replaced_after_commit_permission() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"original").unwrap();
    let mut job = f.job(8);
    job.options.conflict = ConflictPolicy::Overwrite;
    let result = execute(job, &Control::default(), |s| {
        if s.status == Status::Committing {
            std::fs::write(f.output(), b"new unrelated version").unwrap();
        }
    });
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "target_changed");
    assert_eq!(std::fs::read(f.output()).unwrap(), b"new unrelated version");
    assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn directory_link_swap_after_scan_is_rejected() {
    let f = Fixture::new();
    let result = execute(f.job(8), &Control::default(), |s| {
        if s.status == Status::Running {
            std::fs::rename(f.0.join("输入"), f.0.join("original-input")).unwrap();
            std::os::unix::fs::symlink(f.0.join("original-input"), f.0.join("输入")).unwrap();
        }
    });
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "source_changed");
    assert!(!f.output().exists());
}

#[test]
fn tar_and_gzip_use_the_same_safe_creation_extraction_rename_and_cancel_barriers() {
    for (extension, method, format) in [
        (".tar", 0, Format::Tar),
        (".tar.gz", 8, Format::TarGzip),
        (".tar.xz", 32, Format::TarXz),
        (".tar.lz4", 256, Format::TarLz4),
        (".tar.zst", 93, Format::TarZstd),
    ] {
        let f = Fixture::new();
        let mut job = f.job(method);
        job.options.name = format!("archive{extension}");
        let options = job.options.clone();
        let done = execute(job, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded, "{}", done.error);
        let path = f.0.join("output").join(&options.name);
        let original = std::fs::read(&path).unwrap();
        let archive = crate::Archive::open(&path, &Cancellation::default()).unwrap();
        assert_eq!(archive.format(), format);
        let destination = f.0.join("extracted");
        std::fs::create_dir(&destination).unwrap();
        let extraction = crate::extraction::Options {
            target: destination.to_string_lossy().into_owned(),
            all: true,
            selected: vec![],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Ask,
            allow_high_ratio: false,
        };
        let mut terminal = None;
        crate::extraction::run(
            archive
                .extraction_job(extraction, &Cancellation::default())
                .unwrap(),
            2,
            &Control::default(),
            &mut |s| terminal = Some(s),
        );
        assert_eq!(terminal.unwrap().status, Status::Succeeded);
        assert_eq!(
            std::fs::read(destination.join("输入/文件.txt")).unwrap(),
            std::fs::read(f.0.join("输入/文件.txt")).unwrap()
        );
        let mut renamed = options.clone();
        renamed.conflict = ConflictPolicy::Rename;
        assert_eq!(
            execute(
                Job {
                    target_identity: None,
                    input_selection: None,
                    options: renamed
                },
                &Control::default(),
                |_| {}
            )
            .status,
            Status::Succeeded
        );
        assert!(
            f.0.join("output")
                .join(format!("archive (2){extension}"))
                .is_file()
        );
        let mut overwrite = options;
        overwrite.conflict = ConflictPolicy::Overwrite;
        let cancel = Control::default();
        let stopped = execute(
            Job {
                target_identity: None,
                input_selection: None,
                options: overwrite,
            },
            &cancel,
            |s| {
                if s.status == Status::Verifying {
                    cancel.cancel();
                }
            },
        );
        assert_eq!(stopped.status, Status::Cancelled);
        assert_eq!(std::fs::read(path).unwrap(), original);
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 2);
    }
}

#[test]
fn gzip_ratio_requires_explicit_intent_and_opt_in_still_uses_the_safe_output_job() {
    let f = Fixture::new();
    let input = f.0.join("输入/文件.txt");
    std::fs::write(&input, vec![0; 32 * 1024 * 1024]).unwrap();
    let mut create = f.job(8);
    create.options.name = "ratio.tar.gz".into();
    assert_eq!(
        execute(create, &Control::default(), |_| {}).status,
        Status::Succeeded
    );
    let path = f.0.join("output/ratio.tar.gz");
    let archive = crate::Archive::open(&path, &Cancellation::default()).unwrap();
    let target = f.0.join("ratio-output");
    std::fs::create_dir(&target).unwrap();
    let mut options = crate::extraction::Options {
        target: target.to_string_lossy().into_owned(),
        all: true,
        selected: vec![],
        directory: String::new(),
        create_folder: false,
        shell_layout: 0,
        conflict: ConflictPolicy::Ask,
        allow_high_ratio: false,
    };
    let admission = archive.extraction_job(options.clone(), &Cancellation::default());
    assert!(
        matches!(admission, Err("high_ratio")),
        "expected high-ratio admission, got {:?}, archive bytes {}",
        admission.err(),
        std::fs::metadata(&path).unwrap().len()
    );
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    options.allow_high_ratio = true;
    let mut terminal = None;
    crate::extraction::run(
        archive
            .extraction_job(options, &Cancellation::default())
            .unwrap(),
        3,
        &Control::default(),
        &mut |s| terminal = Some(s),
    );
    assert_eq!(terminal.unwrap().status, Status::Succeeded);
    assert_eq!(
        std::fs::metadata(target.join("输入/文件.txt"))
            .unwrap()
            .len(),
        32 * 1024 * 1024
    );
}

#[test]
fn macos_metadata_is_filtered_from_creation_in_all_formats() {
    for (extension, format) in [
        ("zip", Format::Zip),
        ("tar", Format::Tar),
        ("tar.gz", Format::TarGzip),
    ] {
        let f = Fixture::new();
        for path in [
            "输入/__MACOSX",
            "输入/子目录/_MACOSX",
            "输入/仅元数据/下级",
            "__MACOSX",
        ] {
            std::fs::create_dir_all(f.0.join(path)).unwrap();
        }
        for path in [
            ".DS_Store",
            "__MACOSX/._root",
            "输入/.DS_Store",
            "输入/__MACOSX/._file",
            "输入/子目录/.DS_Store",
            "输入/子目录/_MACOSX/._file",
            "输入/仅元数据/下级/.DS_Store",
        ] {
            std::fs::write(f.0.join(path), b"metadata").unwrap();
        }
        let mut job = f.job(if extension == "tar" { 0 } else { 8 });
        job.options.name = format!("archive.{extension}");
        job.options.inputs.extend([
            f.0.join(".DS_Store").to_string_lossy().into_owned(),
            f.0.join("__MACOSX").to_string_lossy().into_owned(),
        ]);
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        assert_eq!(result.committed_files, 2);
        assert_eq!(result.created_directories, 2);
        let path = f.0.join(format!("output/archive.{extension}"));
        let bytes = std::fs::read(&path).unwrap();
        let rows = codec(format)
            .scan(
                &mut std::io::Cursor::new(&bytes),
                &Cancellation::default(),
                crate::formats::limits(format),
            )
            .unwrap();
        assert_eq!(rows.len(), 4);
        let contents = archive_contents(bytes, format);
        assert_eq!(
            contents["输入/文件.txt"],
            "中文与 ZIP 互操作\n".repeat(1000).as_bytes()
        );
        assert!(contents["输入/empty.bin"].is_empty());
        assert_eq!(
            std::fs::read(f.0.join("输入/__MACOSX/._file")).unwrap(),
            b"metadata"
        );
        if let Some(output) = std::env::var_os("XDZIP_METADATA_INTEROP_OUTPUT") {
            std::fs::create_dir_all(&output).unwrap();
            std::fs::copy(
                &path,
                PathBuf::from(output).join(format!("created.{extension}")),
            )
            .unwrap();
        }
    }
}
#[test]
fn metadata_only_creation_fails_before_encoding_or_conflict_and_preserves_outputs() {
    for extension in ["zip", "tar", "tar.gz"] {
        for selected in [".DS_Store", "__MACOSX", "仅元数据"] {
            for existing in [false, true] {
                let f = Fixture::new();
                std::fs::create_dir_all(f.0.join("仅元数据/下级/__MACOSX")).unwrap();
                std::fs::create_dir(f.0.join("__MACOSX")).unwrap();
                std::fs::write(f.0.join(".DS_Store"), b"metadata").unwrap();
                std::fs::write(f.0.join("__MACOSX/._file"), b"metadata").unwrap();
                std::fs::write(f.0.join("仅元数据/下级/__MACOSX/._file"), b"metadata").unwrap();
                let name = format!("archive.{extension}");
                let path = f.0.join("output").join(&name);
                if existing {
                    std::fs::write(&path, b"owned original").unwrap();
                }
                let mut job = f.job(if extension == "tar" { 0 } else { 8 });
                job.options.name = name;
                job.options.inputs = vec![f.0.join(selected).to_string_lossy().into_owned()];
                job.options.conflict = ConflictPolicy::Overwrite;
                let result = execute(job, &Control::default(), |s| {
                    assert!(!matches!(
                        s.status,
                        Status::Running | Status::Verifying | Status::Waiting
                    ));
                });
                assert_eq!(result.status, Status::Failed);
                assert_eq!(result.error, "empty_input");
                assert_eq!(result.committed_files, 0);
                assert_eq!(result.written_bytes, 0);
                if existing {
                    assert_eq!(std::fs::read(path).unwrap(), b"owned original");
                } else {
                    assert!(!path.exists());
                }
                assert_eq!(
                    std::fs::read_dir(f.0.join("output")).unwrap().count(),
                    usize::from(existing)
                );
            }
        }
    }
}
#[test]
fn metadata_filter_also_applies_to_encrypted_and_numbered_split_creation() {
    for (encrypted, split) in [(true, false), (false, true), (true, true)] {
        let f = Fixture::new();
        std::fs::write(f.0.join("输入/.DS_Store"), b"metadata").unwrap();
        std::fs::create_dir(f.0.join("输入/__MACOSX")).unwrap();
        std::fs::write(f.0.join("输入/__MACOSX/._file"), b"metadata").unwrap();
        let mut job = f.job(8);
        if encrypted {
            job.options.password = Some(Password::new("test password".into()).unwrap());
        }
        if split {
            job.options.volume_bytes = 128;
        }
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        let mut bytes = Vec::new();
        if split {
            assert!(result.output_parts > 1);
            for part in 1..=result.output_parts {
                bytes.extend(
                    std::fs::read(f.0.join(format!("output/archive.zip.{part:03}"))).unwrap(),
                );
            }
        } else {
            bytes = std::fs::read(f.output()).unwrap();
        }
        let rows = ZipCodec
            .scan(
                &mut std::io::Cursor::new(bytes),
                &Cancellation::default(),
                ScanLimits::default(),
            )
            .unwrap();
        assert_eq!(rows.len(), 4);
        assert!(
            rows.iter()
                .all(|r| !r.raw_name.windows(9).any(|s| s == b".DS_Store")
                    && !r.raw_name.windows(8).any(|s| s == b"__MACOSX"))
        );
    }
}

#[test]
fn native_creation_capabilities_are_format_specific() {
    let fixture = Fixture::new();
    let mut options = fixture.job(32).options;
    options.name = "archive.7z".into();
    assert!(options.bounded());
    options.solid = true;
    assert!(options.bounded());
    options.encrypt_headers = true;
    assert!(!options.bounded());
    options.password = Some(Password::new("test secret".into()).unwrap());
    assert!(options.bounded());
    options.volume_bytes = 4096;
    assert!(options.bounded());
    options.name = "archive.rar".into();
    assert!(!options.bounded());
    options.name = "archive.zip".into();
    options.method = 8;
    assert!(!options.bounded());
    options.solid = false;
    options.encrypt_headers = false;
    assert!(options.bounded());
}
#[test]
fn lzh_creation_levels_and_aliases_publish_only_after_full_name_and_content_verification() {
    for suffix in ["lzh", "lha"] {
        for level in [1, 6, 9] {
            let f = Fixture::new();
            let mut job = f.job(259);
            job.options.name = format!("archive.{suffix}");
            job.options.level = level;
            assert!(job.options.bounded());
            let result = execute(job, &Control::default(), |_| {});
            assert_eq!(result.status, Status::Succeeded, "{}", result.error);
            assert_eq!(result.verified_files, 2);
            assert_eq!(result.committed_files, 2);
            let path = f.0.join(format!("output/archive.{suffix}"));
            let cancel = Cancellation::default();
            let archive = crate::Archive::open(&path, &cancel).unwrap();
            assert_eq!(archive.format, Format::Lha);
            assert!(archive.update_allowed && archive.rows.iter().all(|r| !r.warning));
            let contents = archive_contents(std::fs::read(&path).unwrap(), Format::Lha);
            assert_eq!(
                contents["输入/文件.txt"],
                std::fs::read(f.0.join("输入/文件.txt")).unwrap()
            );
            assert_eq!(contents["输入/empty.bin"], b"");
            let mut checked = None;
            crate::checking::run(
                archive.check_job(&cancel).unwrap(),
                2,
                &Control::default(),
                &mut |s| checked = Some(s),
            );
            let checked = checked.unwrap();
            assert_eq!(checked.status, Status::Succeeded, "{}", checked.error);
            assert_eq!(checked.verified_files, 2);
            let target = f.0.join("extracted");
            std::fs::create_dir(&target).unwrap();
            let options = crate::extraction::Options {
                target: target.to_string_lossy().into_owned(),
                all: true,
                selected: vec![],
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: ConflictPolicy::Ask,
                allow_high_ratio: true,
            };
            let mut extracted = None;
            crate::extraction::run(
                archive.extraction_job(options, &cancel).unwrap(),
                3,
                &Control::default(),
                &mut |s| extracted = Some(s),
            );
            let extracted = extracted.unwrap();
            assert_eq!(extracted.status, Status::Succeeded, "{}", extracted.error);
            assert_eq!(
                std::fs::read(target.join("输入/文件.txt")).unwrap(),
                contents["输入/文件.txt"]
            );
            assert!(target.join("输入/空目录").is_dir());
        }
    }
}
#[test]
fn lzh_source_change_or_cancel_during_verification_preserves_old_destination_and_cleans_stage() {
    for mutate in [false, true] {
        let f = Fixture::new();
        let path = f.0.join("output/archive.lzh");
        std::fs::write(&path, b"owned old destination").unwrap();
        let mut job = f.job(259);
        job.options.name = "archive.lzh".into();
        job.options.conflict = ConflictPolicy::Overwrite;
        let control = Control::default();
        let result = execute(job, &control, |s| {
            if s.status == Status::Verifying {
                if mutate {
                    std::fs::write(f.0.join("输入/文件.txt"), b"source changed").unwrap();
                } else {
                    control.cancel();
                }
            }
        });
        assert_eq!(
            result.status,
            if mutate {
                Status::Failed
            } else {
                Status::Cancelled
            }
        );
        if mutate {
            assert_eq!(result.error, "source_changed");
        }
        assert_eq!(result.committed_files, 0);
        assert_eq!(std::fs::read(path).unwrap(), b"owned old destination");
        assert_eq!(std::fs::read_dir(f.0.join("output")).unwrap().count(), 1);
    }
}

#[test]
fn custom_exclusions_apply_before_encoding_and_conflict() {
    let f = Fixture::new();
    let dir = f.0.join("输入/子目录");
    std::fs::create_dir_all(dir.join("cache")).unwrap();
    std::fs::write(dir.join("cache/keep.txt"), b"cached").unwrap();
    std::fs::write(dir.join("local.tmp"), b"temporary").unwrap();
    std::fs::write(dir.join("keep.txt"), b"kept").unwrap();
    let mut job = f.job(8);
    job.options.exclusions =
        xdzip_domain::pattern::Exclusions::parse(["*.tmp", "cache/", "输入/文件.txt", "empty.bin"])
            .unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(result.committed_files, 1);
    assert_eq!(result.created_directories, 3);
    let original = std::fs::read(f.output()).unwrap();
    let contents = archive_contents(original.clone(), Format::Zip);
    assert_eq!(contents["输入/子目录/keep.txt"], b"kept");
    let mut job = f.job(8);
    job.options.exclusions = xdzip_domain::pattern::Exclusions::parse(["输入/"]).unwrap();
    let result = execute(job, &Control::default(), |s| {
        assert_ne!(s.status, Status::Waiting)
    });
    assert_eq!(result.error, "empty_input");
    assert_eq!(result.committed_files, 0);
    assert_eq!(std::fs::read(f.output()).unwrap(), original);
}

#[test]
fn excluded_explicit_input_still_protects_its_output_identity() {
    let f = Fixture::new();
    std::fs::write(f.output(), b"previous").unwrap();
    let mut job = f.job(8);
    job.options
        .inputs
        .push(f.output().to_string_lossy().into_owned());
    job.options.conflict = ConflictPolicy::Overwrite;
    job.options.exclusions = xdzip_domain::pattern::Exclusions::parse(["*.zip"]).unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "protected_source");
    assert_eq!(std::fs::read(f.output()).unwrap(), b"previous");
}

#[test]
fn conversion_protects_source_and_cancels_before_publication() {
    let f = Fixture::new();
    let made = execute(f.job(8), &Control::default(), |_| {});
    assert_eq!(made.status, Status::Succeeded);
    let path = f.output();
    let original = std::fs::read(&path).unwrap();
    let archive = crate::Archive::open(&path, &Cancellation::default()).unwrap();
    for cancel in [true, false] {
        let mut job = f.job(8);
        job.options.inputs.clear();
        job.options.conflict = ConflictPolicy::Overwrite;
        if cancel {
            job.options.name = "converted.zip".into();
        }
        let selection = extraction::Options {
            target: job.options.target.clone(),
            all: true,
            selected: vec![],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Overwrite,
            allow_high_ratio: false,
        };
        let input = archive
            .extraction_job_with_names(selection, &Cancellation::default(), true)
            .unwrap();
        let control = Control::default();
        let mut terminal = None;
        run_with_input(job, Some(input), 42, &control, &mut |s| {
            if cancel && s.status == Status::Verifying {
                assert!(control.cancel());
            }
            if s.status.terminal() {
                terminal = Some(s);
            }
        });
        let result = terminal.unwrap();
        assert_eq!(result.kind, extraction::TaskKind::Convert);
        assert_eq!(
            result.error,
            if cancel {
                "cancelled"
            } else {
                "protected_source"
            }
        );
        assert_eq!(result.committed_files, 0);
        assert!(!result.cleanup_warning);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1
        );
    }
}

#[test]
fn reviewed_plan_matches_publication_and_stops_on_changes() {
    use serde_json::{Value, json};
    use xdzip_domain::pattern::Exclusions;
    let f = Fixture::new();
    let root = f.0.join("输入");
    let folder = root.join("sub");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(
        root.join(".gitignore"),
        "# test\n*.tmp\n\\#local\n/cache/\n",
    )
    .unwrap();
    std::fs::write(folder.join(".gitignore"), "!ok.tmp\n!never.tmp\n").unwrap();
    std::fs::create_dir(root.join("cache")).unwrap();
    for name in [
        "sub/ok.tmp",
        "sub/never.tmp",
        "sub/no.tmp",
        "sub/.env",
        "id_ed25519",
        "#local",
        ".DS_Store",
    ] {
        std::fs::write(root.join(name), "not-a-real-secret").unwrap();
    }
    let options = json!({"paths":[root],"names":["archive.zip"],"target":f.0.join("output"),
        "manual":"never.tmp","project":".gitignore","volume":0,"omitted":{"0":["输入/id_ed25519"]}});
    let review = |o: &Value| {
        serde_json::from_str::<Value>(&plan::preview(&o.to_string(), &|| false)).unwrap()
    };
    std::fs::write(root.join("cache/ignored.txt"), "ignored").unwrap();
    let mut overlap = options.clone();
    overlap["paths"] = json!([root, root.join("cache/ignored.txt"), folder.join("no.tmp")]);
    assert_eq!(review(&overlap), review(&options));
    let result = review(&options);
    assert_eq!(result["risks"], 1, "{result}");
    assert!(!result.to_string().contains("not-a-real-secret"));
    assert!(!f.output().exists());
    let policy = || {
        plan::reviewed(
            Exclusions::parse(["never.tmp"]).unwrap(),
            &result["outputs"][0]["policy"].to_string(),
        )
        .unwrap()
    };
    let mut job = f.job(8);
    job.options.exclusions = policy();
    let actual = execute(job, &Control::default(), |_| {});
    assert_eq!(actual.status, Status::Succeeded, "{}", actual.error);
    let contents = archive_contents(std::fs::read(f.output()).unwrap(), Format::Zip);
    for row in result["rows"].as_array().unwrap() {
        if row["dir"] == true {
            continue;
        }
        assert_eq!(
            contents.contains_key(row["path"].as_str().unwrap()),
            row["why"].is_null(),
            "{row}"
        );
    }
    assert!(contents.contains_key("输入/sub/ok.tmp"));
    assert!(!contents.contains_key("输入/sub/never.tmp"));
    assert!(!contents.contains_key("输入/sub/no.tmp"));
    assert!(!contents.contains_key("输入/id_ed25519"));
    assert!(!contents.contains_key("输入/#local"));
    std::fs::remove_file(f.output()).unwrap();
    std::fs::write(folder.join("new.txt"), "later").unwrap();
    let mut job = f.job(8);
    job.options.exclusions = policy();
    let actual = execute(job, &Control::default(), |_| {});
    assert_eq!(actual.error, "source_changed");
    assert!(!f.output().exists());
    let mut custom = options.clone();
    custom["project"] = json!("../outside");
    assert_eq!(review(&custom)["error"], "invalid_rules");
    custom["project"] = json!(".ignore");
    assert_eq!(review(&custom)["error"], "invalid_rules");
    std::fs::write(root.join(".ignore"), "/sub/*.tmp\n").unwrap();
    assert!(review(&custom)["error"].is_null());
    assert!(plan::preview(&options.to_string(), &|| true).contains("cancelled"));
}

#[test]
fn review_outputs_are_independent_and_capacity_is_rounded_up() {
    use serde_json::{Value, json};
    let f = Fixture::new();
    let a = f.0.join("a");
    let b = f.0.join("b");
    std::fs::write(&a, [0; 30]).unwrap();
    std::fs::write(&b, [0; 31]).unwrap();
    std::fs::write(f.0.join("output/a.7z.002"), "existing").unwrap();
    let mut request = json!({"paths":[a,b],"names":["a.7z","b.7z"],"target":f.0.join("output"),"separate":true,"manual":"","project":"","volume":10});
    let review = |o: &Value| {
        serde_json::from_str::<Value>(&plan::preview(&o.to_string(), &|| false)).unwrap()
    };
    let result = review(&request);
    assert_eq!(result["outputs"][0]["parts"], 3);
    assert_eq!(result["outputs"][0]["conflict"], true);
    assert_eq!(result["outputs"][1]["parts"], 4);
    request["names"] = json!(["a.zip", "A.zip"]);
    assert_eq!(review(&request)["error"], "unsafe_name");
}

#[test]
fn extension_fix_rechecks_identity_and_never_replaces() {
    let f = Fixture::new();
    let initial = f.0.join("report.bin");
    let dest = f.0.join("report.zip");
    let bytes = include_bytes!("../../../../tests/fixtures/zip/normal.zip");
    std::fs::write(&initial, bytes).unwrap();
    let c = Cancellation::default();
    let a = crate::Archive::open(&initial, &c).unwrap();
    assert_eq!(a.suggested_name().as_deref(), Some("report.zip"));
    std::fs::write(&dest, b"occupied").unwrap();
    assert!(a.correct_name(&c).is_err());
    assert_eq!(std::fs::read(&dest).unwrap(), b"occupied");
    std::fs::remove_file(&dest).unwrap();
    a.correct_name(&c).unwrap();
    assert!(!initial.exists());
    assert_eq!(std::fs::read(&dest).unwrap(), bytes);
    let b = crate::Archive::open(&dest, &c).unwrap();
    assert_eq!(b.suggested_name(), None);
    std::fs::copy(&dest, &initial).unwrap();
    assert!(a.correct_name(&c).is_err());
}

#[test]
fn smart_policy_and_bounded_inspection() {
    let f = Fixture::new();
    let mut job = f.job(65534);
    job.options.name = "manual.7z".into();
    assert!(!job.options.valid_output());
    job.options.name = "archive.zip".into();
    assert!(job.options.valid_output());
    for n in 0..140 {
        std::fs::write(f.0.join(format!("输入/{n:04}.txt")), b"plain text").unwrap();
    }
    std::fs::write(f.0.join("输入/0000.jpg"), b"%PDF-1.7").unwrap();
    std::fs::write(
        f.0.join("输入/last"),
        include_bytes!("../../../../tests/fixtures/zip/normal.zip"),
    )
    .unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let c = Cancellation::default();
    let archive = crate::Archive::open(&f.output(), &c).unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&archive.inspect_types(0, 0, &c).unwrap()).unwrap();
    assert_eq!(report["scanned"], 64);
    assert_eq!(report["files"], 144);
    assert_eq!(report["entries"].as_array().unwrap().len(), 128);
    assert_eq!(report["entries"][0]["kind"], "PDF");
    assert_eq!(report["entries"][0]["hints"][0], "mismatch");
    let last = archive
        .rows
        .iter()
        .find(|r| r.display_name.ends_with("last"))
        .unwrap();
    let single: serde_json::Value =
        serde_json::from_slice(&archive.inspect_types(last.id.get(), 0, &c).unwrap()).unwrap();
    assert_eq!(single["entries"][0]["kind"], "ZIP");
    assert_eq!(single["scanned"], 1);
}
