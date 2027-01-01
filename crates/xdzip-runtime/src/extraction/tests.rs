use super::*;
use crate::Archive;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(1);
pub(super) struct Target(pub(super) PathBuf);
impl Target {
    pub(super) fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "xdzip-task-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
    pub(super) fn options(&self) -> Options {
        Options {
            target: self.0.to_string_lossy().into(),
            all: true,
            selected: vec![],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Ask,
            allow_high_ratio: false,
        }
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
pub(super) fn archive(name: &str) -> Archive {
    Archive::open(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/extract")
            .join(name),
        &Cancellation::default(),
    )
    .unwrap()
}
pub(super) fn execute(
    archive: &Archive,
    options: Options,
    control: &Control,
    mut on_event: impl FnMut(&Snapshot),
) -> Snapshot {
    let job = archive
        .extraction_job(options, &Cancellation::default())
        .unwrap();
    let mut last = None;
    run(job, 1, control, &mut |s| {
        on_event(&s);
        last = Some(s);
    });
    last.unwrap()
}

fn reviewed(a: &Archive, target: &Target, rules: &OutputRules) -> Snapshot {
    let job = a
        .extraction_with_rules(target.options(), &Cancellation::default(), false, rules)
        .unwrap();
    let control = Control::default();
    let mut last = None;
    run(job, 3, &control, &mut |s| {
        if s.prompt.is_some() {
            control.cancel();
        }
        last = Some(s);
    });
    last.unwrap()
}

#[test]
fn reviewed_content_compares_bytes_and_preserves_identical_files() {
    let target = Target::new();
    let a = archive("tree.zip");
    let rules = OutputRules::default().with_review(vec![], 1, 1, 1).unwrap();
    let path = target.0.join("data.bin");
    let data = (0..=255u8).cycle().take(262144).collect::<Vec<_>>();
    let mut different = data.clone();
    different[1024] ^= 1;
    std::fs::write(&path, different).unwrap();
    let done = reviewed(&a, &target, &rules);
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(std::fs::read(&path).unwrap(), data);
    let before = xdzip_io::FileVersion::read(&std::fs::File::open(&path).unwrap()).unwrap();
    let again = reviewed(&a, &target, &rules);
    assert_eq!((again.committed_files, again.skipped_files), (0, 3));
    assert_eq!(
        before,
        xdzip_io::FileVersion::read(&std::fs::File::open(&path).unwrap()).unwrap()
    );
}

#[test]
fn reviewed_newer_requires_reliable_dates_and_keeps_restricted_targets() {
    let target = Target::new();
    let mut a = archive("tree.zip");
    let path = target.0.join("data.bin");
    std::fs::write(&path, b"old").unwrap();
    std::fs::write(target.0.join("照片"), b"keep").unwrap();
    let rules = OutputRules::default().with_review(vec![], 2, 1, 1).unwrap();
    let pos = a
        .rows
        .iter()
        .position(|e| e.display_name == "data.bin")
        .unwrap();
    let original = a.rows[pos].modified_dos;
    std::sync::Arc::make_mut(&mut a.rows)[pos].modified_dos = 0;
    let first = reviewed(&a, &target, &rules);
    assert_eq!(first.status, Status::Succeeded, "{}", first.error);
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    assert_eq!(std::fs::read(target.0.join("照片")).unwrap(), b"keep");
    std::sync::Arc::make_mut(&mut a.rows)[pos].modified_dos = original;
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(946684800))
        .unwrap();
    let done = reviewed(&a, &target, &rules);
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 262144);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(2_208_988_800))
        .unwrap();
    assert_eq!(reviewed(&a, &target, &rules).committed_files, 0);
}

#[test]
fn reviewed_apply_all_never_overwrites_a_later_directory() {
    let a = archive("tree.zip");
    let target = Target::new();
    std::fs::create_dir(target.0.join("照片")).unwrap();
    std::fs::write(target.0.join("照片/说明.txt"), b"original").unwrap();
    std::fs::create_dir(target.0.join("data.bin")).unwrap();
    std::fs::write(target.0.join("data.bin/keep"), b"keep").unwrap();
    let control = Control::default();
    let mut prompts = 0;
    let done = execute(&a, target.options(), &control, |s| {
        if let Some(p) = &s.prompt {
            prompts += 1;
            assert!(p.overwrite_allowed);
            assert!(control.decide(p.id, ConflictPolicy::Overwrite, true));
        }
    });
    assert_eq!(prompts, 1);
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert!(target.0.join("data (1).bin").is_file());
    assert_eq!(
        std::fs::read(target.0.join("data.bin/keep")).unwrap(),
        b"keep"
    );
}

#[test]
fn reviewed_omissions_match_physical_ids_and_do_not_authorize_previews() {
    let a = archive("tree.zip");
    let target = Target::new();
    let id = a
        .rows
        .iter()
        .find(|e| e.display_name == "data.bin")
        .unwrap()
        .id
        .get();
    let rules = OutputRules::default()
        .with_review(vec![id], 0, 2, 2)
        .unwrap();
    let report = a
        .output_plan(target.options(), &rules, None, &Cancellation::default())
        .unwrap();
    assert!(
        report
            .items
            .iter()
            .any(|item| item.id == id && item.action == "excluded")
    );
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
    std::fs::create_dir(target.0.join("照片")).unwrap();
    let done = reviewed(&a, &target, &rules);
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert!(!target.0.join("data.bin").exists());
    assert!(target.0.join("照片 (1)/说明.txt").is_file());
    assert!(
        OutputRules::default()
            .with_review(vec![0], 0, 0, 0)
            .is_err()
    );
    assert!(OutputRules::default().with_review(vec![], 0, 0, 3).is_err());
}

#[test]
fn restart_compares_verified_outputs_and_never_replaces_changed_files() {
    let target = Target::new();
    let a = archive("tree.zip");
    let rules = OutputRules::default().with_reconciliation();
    let resume = || {
        let job = a
            .extraction_with_rules(target.options(), &Cancellation::default(), false, &rules)
            .unwrap();
        let mut last = None;
        run(job, 2, &Control::default(), &mut |s| last = Some(s));
        last.unwrap()
    };
    let path = target.0.join("data.bin");
    let data = (0..=255u8).cycle().take(262144).collect::<Vec<_>>();
    std::fs::write(&path, &data).unwrap();
    let before = xdzip_io::FileVersion::read(&std::fs::File::open(&path).unwrap()).unwrap();
    let done = resume();
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!((done.committed_files, done.skipped_files), (2, 1));
    assert_eq!(
        before,
        xdzip_io::FileVersion::read(&std::fs::File::open(&path).unwrap()).unwrap()
    );
    let again = resume();
    assert_eq!((again.committed_files, again.skipped_files), (0, 3));
    let other = vec![42; data.len()];
    std::fs::write(&path, &other).unwrap();
    assert_eq!(resume().error, "target_changed");
    assert_eq!(std::fs::read(&path).unwrap(), other);
    let mut options = target.options();
    options.conflict = ConflictPolicy::Overwrite;
    assert!(
        a.extraction_with_rules(options, &Cancellation::default(), false, &rules)
            .is_err()
    );
}

#[test]
fn large_zip_limits_follow_the_filtered_selection_and_never_change_defaults() {
    let target = Target::new();
    let cancel = Cancellation::default();
    let mut zip = archive("tree.zip");
    let large = OutputRules::default().with_large_zip();
    let standard = OutputRules::default();
    let options = target.options();
    let set_sizes = |a: &mut Archive, sizes: [u64; 3]| {
        assert_eq!(a.rows.iter().filter(|e| !e.directory).count(), 3);
        let files = Arc::make_mut(&mut a.rows)
            .iter_mut()
            .filter(|e| !e.directory);
        for (entry, size) in files.zip(sizes) {
            entry.size = size;
            entry.packed_size = size;
        }
    };
    for (sizes, normal, extended) in [
        (
            [MAX_FILE_BYTES, MAX_FILE_BYTES, 4 << 30],
            None,
            Some("invalid_options"),
        ),
        ([MAX_FILE_BYTES + 1, 0, 0], Some("file_quota"), None),
        (
            [MAX_FILE_BYTES, MAX_FILE_BYTES, (4 << 30) + 1],
            Some("task_quota"),
            None,
        ),
        (
            [LARGE_FILE_BYTES, LARGE_FILE_BYTES, 0],
            Some("file_quota"),
            None,
        ),
        (
            [LARGE_FILE_BYTES + 1, 0, 0],
            Some("file_quota"),
            Some("file_quota"),
        ),
        (
            [LARGE_FILE_BYTES, LARGE_FILE_BYTES, 1],
            Some("file_quota"),
            Some("task_quota"),
        ),
        ([u64::MAX, 1, 0], Some("file_quota"), Some("file_quota")),
    ] {
        set_sizes(&mut zip, sizes);
        let check = |rules| {
            zip.extraction_with_rules(options.clone(), &cancel, false, rules)
                .err()
        };
        assert_eq!(check(&standard), normal);
        assert_eq!(check(&large), extended);
        assert_eq!(check(&standard), normal);
        let report = zip
            .output_plan(options.clone(), &large, None, &cancel)
            .unwrap();
        assert_eq!(report.largest, *sizes.iter().max().unwrap());
        assert_eq!(
            report.declared,
            sizes.into_iter().fold(0u64, u64::saturating_add)
        );
        if normal.is_none() {
            assert_eq!(report.capacity, "");
        } else if extended.is_some() {
            assert_eq!(report.capacity, "limit");
            assert!(report.blocked > 0);
        } else {
            assert_eq!(report.required, Some(report.declared));
            assert_eq!(
                report.capacity,
                plan::check_space(report.declared, report.available)
                    .err()
                    .unwrap_or("confirm")
            );
        }
    }
    set_sizes(&mut zip, [MAX_FILE_BYTES + 1, 0, 0]);
    let first = Arc::make_mut(&mut zip.rows)
        .iter_mut()
        .find(|e| !e.directory)
        .unwrap();
    first.packed_size = 1;
    assert!(matches!(
        zip.extraction_with_rules(options.clone(), &cancel, false, &large),
        Err("high_ratio")
    ));
    let filtered = OutputRules::parse(WriteMode::All, 0, false, "bin,txt").unwrap();
    let report = zip
        .output_plan(options.clone(), &filtered, None, &cancel)
        .unwrap();
    assert_eq!(report.declared, 0);
    assert_eq!(report.capacity, "");
    let mut shell = options.clone();
    shell.shell_layout = 1;
    assert!(matches!(
        zip.extraction_with_rules(shell, &cancel, false, &large),
        Err("invalid_options")
    ));
    let mut other = zip;
    other.format = xdzip_codec_api::Format::SevenZip;
    for row in Arc::make_mut(&mut other.rows) {
        row.format = other.format;
    }
    assert!(matches!(
        other.extraction_with_rules(options.clone(), &cancel, false, &large),
        Err("file_quota")
    ));
    assert_eq!(
        other
            .output_plan(options, &large, None, &cancel)
            .unwrap()
            .capacity,
        "unsupported"
    );
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}

#[test]
fn large_zip_requires_known_space_and_checks_it_before_creating_output() {
    assert_eq!(
        plan::check_space(LARGE_TASK_BYTES, Some(LARGE_TASK_BYTES)),
        Ok(())
    );
    assert_eq!(
        plan::check_space(LARGE_TASK_BYTES, Some(LARGE_TASK_BYTES - 1)),
        Err("disk_full")
    );
    assert_eq!(
        plan::check_space(MAX_FILE_BYTES + 1, None),
        Err("space_unknown")
    );
    let mut zip = archive("stored.zip");
    let target = Target::new();
    let mut options = target.options();
    options.create_folder = true;
    let entry = &mut Arc::make_mut(&mut zip.rows)[0];
    entry.size = MAX_FILE_BYTES + 1;
    entry.packed_size = entry.size;
    entry.decoded_name = None;
    entry.raw_name = b"../escape".to_vec();
    let rules = OutputRules::default().with_large_zip();
    assert!(
        zip.extraction_with_rules(options, &Cancellation::default(), false, &rules)
            .is_err()
    );
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}

#[test]
#[ignore = "Requires the generated ZIP64 data.bin boundary fixture and 8 GiB of free space"]
fn large_zip_actual_bytes_cancel_disk_failure_and_verified_publication() {
    use std::io::{Read, Seek, SeekFrom};
    let source = PathBuf::from(std::env::var_os("XDZIP_LARGE_ZIP_FIXTURE").unwrap());
    let cancel = Cancellation::default();
    let zip = Archive::open(&source, &cancel).unwrap();
    let size = MAX_FILE_BYTES + 1;
    let large = OutputRules::default().with_large_zip();
    for attempt in ["cancel", "short_write", "complete"] {
        let target = Target::new();
        let options = target.options();
        assert!(matches!(
            zip.extraction_job(options.clone(), &cancel),
            Err("file_quota")
        ));
        let report = zip
            .output_plan(options.clone(), &large, None, &cancel)
            .unwrap();
        assert_eq!(report.capacity, "confirm");
        assert_eq!(report.required, Some(size));
        assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
        let job = zip
            .extraction_with_rules(options, &cancel, false, &large)
            .unwrap();
        let control = Control::default();
        let mut last = None;
        if attempt == "short_write" {
            execute::inject_disk_full(Some(4096));
        }
        run(job, 1, &control, &mut |s| {
            if attempt == "cancel" && s.written_bytes > 0 && !s.status.terminal() {
                control.cancel();
            }
            last = Some(s);
        });
        execute::inject_disk_full(None);
        let done = last.unwrap();
        eprintln!(
            "{attempt} status={:?} decoded={} written={} committed={} error={}",
            done.status, done.decoded_bytes, done.written_bytes, done.committed_bytes, done.error
        );
        assert!(!done.cleanup_warning);
        assert_eq!(done.retry_count(), 0);
        if attempt == "complete" {
            assert_eq!(done.status, Status::Succeeded);
            assert_eq!(
                (done.decoded_bytes, done.written_bytes, done.committed_bytes),
                (size, size, size)
            );
            let mut file = std::fs::File::open(target.0.join("data.bin")).unwrap();
            assert_eq!(file.metadata().unwrap().len(), size);
            file.seek(SeekFrom::End(-2)).unwrap();
            let mut tail = [0; 2];
            file.read_exact(&mut tail).unwrap();
            assert_eq!(&tail, b"z!");
        } else {
            if attempt == "cancel" {
                assert_eq!(done.status, Status::Cancelled);
                assert!(done.written_bytes > 0);
            } else {
                assert_eq!(done.error, "disk_full");
                assert_eq!(done.written_bytes, 4096);
            }
            assert_eq!(done.committed_files, 0);
            assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
        }
    }
}

#[test]
fn extraction_requires_the_checked_directory_identity() {
    let target = Target::new();
    let other = Target::new();
    let archive = archive("stored.zip");
    for (checked, status) in [(&other.0, Status::Failed), (&target.0, Status::Succeeded)] {
        let identity = xdzip_io::Grant::for_creation(checked).unwrap().identity();
        let mut job = archive
            .extraction_job(target.options(), &Cancellation::default())
            .unwrap();
        job.target_identity = Some(identity);
        let mut last = None;
        run(job, 1, &Control::default(), &mut |s| last = Some(s));
        let result = last.unwrap();
        assert_eq!(result.status, status, "{}", result.error);
        if status == Status::Failed {
            assert_eq!(result.error, "target_changed");
            assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
        }
    }
}

#[cfg(windows)]
#[test]
fn windows_shared_destination_preserves_extraction_results_and_cleanup() {
    use crate::service::{Command, Payload, start};
    let target = Target::new();
    let permissions = std::process::Command::new("icacls")
        .arg(&target.0)
        .args(["/grant:r", "*S-1-1-0:(OI)(CI)(M)"])
        .output()
        .unwrap();
    assert!(permissions.status.success());
    std::fs::write(target.0.join("stored"), b"occupied").unwrap();
    std::fs::create_dir(target.0.join("stored (2)")).unwrap();
    std::fs::write(target.0.join("stored (2)/keep.txt"), b"existing directory").unwrap();
    let archive = archive("stored.zip");
    let control = Control::default();
    assert!(control.cancel());
    let cancelled = execute(&archive, target.options(), &control, |_| {});
    assert_eq!(cancelled.status, Status::Cancelled);
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 2);

    let mut options = target.options();
    options.shell_layout = 1;
    options.conflict = ConflictPolicy::Overwrite;
    let (client, mut receiver) = start().unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/stored.zip");
    let open = client
        .submit_wait(Command::Open(source.to_str().unwrap().into()))
        .unwrap();
    let page = receiver.receive().unwrap();
    let Payload::Page { session, .. } = page.payload else {
        panic!("expected an archive session");
    };
    assert_eq!(page.request, open);
    assert!(matches!(
        receiver.receive().unwrap().payload,
        Payload::Finished("")
    ));
    let checked = client
        .submit_wait(Command::CheckTarget {
            session,
            path: options.target.clone(),
            target_identity: None,
        })
        .unwrap();
    let event = receiver.receive().unwrap();
    assert_eq!(event.request, checked);
    let Payload::TargetChecked(0, identity) = event.payload else {
        panic!("shared target must pass preflight");
    };
    assert!(matches!(
        receiver.receive().unwrap().payload,
        Payload::Finished("")
    ));
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 2);
    let extract = client
        .submit_wait(Command::Extract {
            session,
            options,
            target_identity: Some(identity),
        })
        .unwrap();
    let succeeded = loop {
        let event = receiver.receive().unwrap();
        match event.payload {
            Payload::Task(snapshot) if snapshot.status.terminal() => break snapshot,
            Payload::Finished(code) if event.request == extract => assert_eq!(code, ""),
            _ => {}
        }
    };
    client.shutdown();
    assert_eq!(succeeded.status, Status::Succeeded, "{}", succeeded.error);
    let published = target.0.join("stored (3)");
    assert_eq!(std::path::Path::new(&succeeded.target), published);
    assert_eq!(succeeded.committed_files, 1);
    assert_eq!(succeeded.created_directories, 1);
    let entry = archive.rows.iter().find(|e| !e.directory).unwrap();
    let name = std::str::from_utf8(&entry.raw_name).unwrap();
    let direct = Target::new();
    let control = execute(&archive, direct.options(), &Control::default(), |_| {});
    assert_eq!(control.status, Status::Succeeded, "{}", control.error);
    assert_eq!(
        std::fs::read(published.join(name)).unwrap(),
        std::fs::read(direct.0.join(name)).unwrap()
    );
    assert_eq!(std::fs::read(target.0.join("stored")).unwrap(), b"occupied");
    assert_eq!(
        std::fs::read(target.0.join("stored (2)/keep.txt")).unwrap(),
        b"existing directory"
    );

    let corrupted = self::archive("crc_bad.zip");
    let failed = execute(&corrupted, target.options(), &Control::default(), |_| {});
    assert_eq!(failed.status, Status::Failed);
    assert_eq!(failed.committed_files, 0);
    assert!(!failed.cleanup_warning);
    assert_eq!(Path::new(&failed.target), target.0);
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 3);

    let here = execute(&archive, target.options(), &Control::default(), |_| {});
    assert_eq!(here.status, Status::Succeeded, "{}", here.error);
    assert_eq!(Path::new(&here.target), target.0);
    assert_eq!(here.created_directories, 0);
    assert_eq!(
        std::fs::read(target.0.join(name)).unwrap(),
        std::fs::read(direct.0.join(name)).unwrap()
    );
    let mut skip = target.options();
    skip.conflict = ConflictPolicy::Skip;
    let skipped = execute(&archive, skip, &Control::default(), |_| {});
    assert_eq!(skipped.committed_files, 0);
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 4);
}
#[test]
fn actual_store_deflate_and_both_descriptor_widths_match_independent_fixture_bytes() {
    for name in [
        "stored.zip",
        "deflate.zip",
        "descriptor.zip",
        "descriptor64.zip",
    ] {
        let target = Target::new();
        let a = archive(name);
        let done = execute(&a, target.options(), &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded, "{name}: {}", done.error);
        let file = a.rows.iter().find(|e| !e.directory).unwrap();
        let actual =
            std::fs::read(target.0.join(std::str::from_utf8(&file.raw_name).unwrap())).unwrap();
        assert_eq!(actual.len() as u64, file.size);
        assert_eq!(done.committed_bytes, file.size);
        assert_eq!(done.committed_files, 1);
        assert!(!done.cleanup_warning);
        assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 1);
    }
}
#[test]
fn integrity_failures_never_replace_old_files_and_remove_private_staging() {
    for name in [
        "crc_bad.zip",
        "trailing.zip",
        "no_end.zip",
        "header_bad.zip",
        "descriptor_bad.zip",
        "descriptor64_bad.zip",
    ] {
        let target = Target::new();
        let a = archive(name);
        let path = target
            .0
            .join(std::str::from_utf8(&a.rows[0].raw_name).unwrap());
        std::fs::write(&path, b"original important content").unwrap();
        let mut options = target.options();
        options.conflict = ConflictPolicy::Overwrite;
        let done = execute(&a, options, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Failed, "{name}");
        assert_eq!(done.error, "integrity_error", "{name}");
        assert_eq!(done.committed_files, 0);
        assert_eq!(std::fs::read(path).unwrap(), b"original important content");
        assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 1);
        assert!(!done.cleanup_warning);
    }
}
#[test]
fn virtual_directory_selection_and_portable_tree_do_not_flatten_paths() {
    let target = Target::new();
    let a = archive("tree.zip");
    let mut options = target.options();
    options.all = false;
    options.selected = vec![format!(
        "d{}",
        a.directories()
            .unwrap()
            .iter()
            .find(|d| d.name == "照片")
            .unwrap()
            .id
    )];
    let done = execute(&a, options, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded);
    assert!(target.0.join("照片/说明.txt").is_file());
    assert!(!target.0.join("data.bin").exists());
    assert_eq!(done.created_directories, 1);
    let target = Target::new();
    let done = execute(&a, target.options(), &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded);
    assert_eq!(done.committed_files, 3);
    assert_eq!(
        std::fs::read(target.0.join("data.bin")).unwrap(),
        (0..=255u8).cycle().take(262144).collect::<Vec<_>>()
    );
}
#[test]
fn overwrite_reuses_existing_directories_and_replaces_files_at_the_original_paths() {
    use std::fs;

    let a = archive("tree.zip");
    for (create_folder, shell_layout, ask) in [
        (false, 0, false),
        (false, 0, true),
        (true, 0, false),
        (false, 1, false),
        (false, 2, false),
    ] {
        let target = Target::new();
        let output = if create_folder || shell_layout != 0 {
            target.0.join(a.output_folder())
        } else {
            target.0.clone()
        };
        fs::create_dir_all(output.join("照片")).unwrap();
        fs::write(output.join("照片/说明.txt"), b"old nested file").unwrap();
        fs::write(output.join("照片/keep.txt"), b"unrelated").unwrap();
        fs::write(output.join("data.bin"), b"old root file").unwrap();

        let mut options = target.options();
        options.create_folder = create_folder;
        options.shell_layout = shell_layout;
        if !ask {
            options.conflict = ConflictPolicy::Overwrite;
        }
        let control = Control::default();
        let mut prompts = 0;
        let done = execute(&a, options, &control, |s| {
            if let Some(prompt) = &s.prompt {
                assert!(ask && prompt.overwrite_allowed);
                assert!(control.decide(prompt.id, ConflictPolicy::Overwrite, true));
                prompts += 1;
            }
        });
        assert_eq!(done.status, Status::Succeeded, "{}", done.error);
        assert_eq!(Path::new(&done.target), output);
        assert_eq!(prompts, usize::from(ask));
        assert_eq!(done.committed_files, 3);
        assert_eq!(done.created_directories, 0);
        assert_eq!(
            fs::read(output.join("照片/说明.txt")).unwrap(),
            "xdzip 实际解压\n".repeat(100).as_bytes()
        );
        assert_eq!(
            fs::read(output.join("照片/keep.txt")).unwrap(),
            b"unrelated"
        );
        assert_eq!(
            fs::read(output.join("data.bin")).unwrap(),
            (0..=255u8).cycle().take(262144).collect::<Vec<_>>()
        );
        assert_eq!(fs::read_dir(output.join("照片")).unwrap().count(), 2);
        assert_eq!(fs::read_dir(&output).unwrap().count(), 3);
        if output != target.0 {
            assert_eq!(fs::read_dir(&target.0).unwrap().count(), 1);
        }
    }
}

#[test]
fn overwrite_reports_file_directory_conflicts_without_numbering_or_replacing() {
    use std::fs;

    let a = archive("tree.zip");
    for directory_in_archive in [true, false] {
        let target = Target::new();
        if directory_in_archive {
            fs::write(target.0.join("照片"), b"keep file").unwrap();
        } else {
            fs::create_dir(target.0.join("照片")).unwrap();
            fs::create_dir(target.0.join("照片/说明.txt")).unwrap();
            fs::write(target.0.join("照片/说明.txt/keep.txt"), b"keep directory").unwrap();
        }

        let mut options = target.options();
        options.conflict = ConflictPolicy::Overwrite;
        let done = execute(&a, options, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Failed);
        assert_eq!(done.error, "output_conflict");
        assert_eq!(done.committed_files, 0);
        assert_eq!(done.created_directories, 0);
        assert_eq!(fs::read_dir(&target.0).unwrap().count(), 1);
        if directory_in_archive {
            assert_eq!(fs::read(target.0.join("照片")).unwrap(), b"keep file");
        } else {
            assert_eq!(fs::read_dir(target.0.join("照片")).unwrap().count(), 1);
            assert_eq!(
                fs::read(target.0.join("照片/说明.txt/keep.txt")).unwrap(),
                b"keep directory"
            );
        }
    }
}

#[test]
fn ordinary_conflict_responses_are_single_use_and_cancel_wakes_waiter() {
    let target = Target::new();
    let a = archive("stored.zip");
    let leaf = std::str::from_utf8(&a.rows[0].raw_name).unwrap();
    std::fs::write(target.0.join(leaf), b"old").unwrap();
    let control = Control::default();
    let done = execute(&a, target.options(), &control, |s| {
        if let Some(p) = &s.prompt {
            assert!(!p.rename_path.is_empty());
            assert!(!control.decide(p.id + 1, ConflictPolicy::Overwrite, false));
            assert!(control.decide(p.id, ConflictPolicy::Rename, true));
            assert!(!control.decide(p.id, ConflictPolicy::Overwrite, false));
        }
    });
    assert_eq!(done.status, Status::Succeeded);
    assert_eq!(done.committed_files, 1);
    assert_eq!(std::fs::read(target.0.join(leaf)).unwrap(), b"old");
    let control = Control::default();
    let done = execute(&a, target.options(), &control, |s| {
        if s.prompt.is_some() {
            control.cancel();
        }
    });
    assert_eq!(done.status, Status::Cancelled);
    assert_eq!(done.committed_files, 0);
    assert_eq!(std::fs::read(target.0.join(leaf)).unwrap(), b"old");
}
#[test]
fn native_filename_equivalence_preserves_content_paths_and_reports_changes() {
    let target = Target::new();
    assert_native_filename_output(&target);
    if let Some(path) = std::env::var_os("XDZIP_TEST_CASE_SENSITIVE_TARGET") {
        let target = Target(PathBuf::from(path).join("native-names"));
        std::fs::create_dir(&target.0).unwrap();
        assert!(distinct_names(&target, "CaseProbe", "caseprobe"));
        assert_native_filename_output(&target);
    }
}

fn distinct_names(target: &Target, first: &str, second: &str) -> bool {
    let first = target.0.join(first);
    let second = target.0.join(second);
    std::fs::File::create_new(&first).unwrap();
    let distinct = match std::fs::File::create_new(&second) {
        Ok(file) => {
            drop(file);
            std::fs::remove_file(&second).unwrap();
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(e) => panic!("{e}"),
    };
    std::fs::remove_file(first).unwrap();
    distinct
}

fn assert_native_filename_output(target: &Target) {
    let case = distinct_names(target, "CaseProbe", "caseprobe");
    let accented_case = distinct_names(target, "Ä-probe", "ä-probe");
    let unicode = distinct_names(target, "é-probe", "e\u{301}-probe");
    let a = archive("native_names.zip");
    let mut options = target.options();
    options.conflict = ConflictPolicy::Rename;
    let done = execute(&a, options, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(done.committed_files, 11);
    assert_eq!(done.skipped_files, 0);
    let expected: [(&str, &str, &[u8]); 11] = [
        ("A.txt", "A.txt", b"first"),
        ("a.txt", if case { "a.txt" } else { "a (2).txt" }, b"second"),
        ("a (1).txt", "a (1).txt", b"original numbered name"),
        ("Docs/first.txt", "Docs/first.txt", b"first branch"),
        (
            "docs/second.txt",
            if case {
                "docs/second.txt"
            } else {
                "docs (1)/second.txt"
            },
            b"second branch",
        ),
        ("café.txt", "café.txt", b"composed"),
        ("Ä.txt", "Ä.txt", b"uppercase accented"),
        (
            "ä.txt",
            if accented_case {
                "ä.txt"
            } else {
                "ä (1).txt"
            },
            b"lowercase accented",
        ),
        (
            "cafe\u{301}.txt",
            if unicode {
                "cafe\u{301}.txt"
            } else {
                "cafe\u{301} (1).txt"
            },
            b"decomposed",
        ),
        ("Résumé/a.txt", "Résumé/a.txt", b"composed parent"),
        (
            "Re\u{301}sume\u{301}/b.txt",
            if unicode {
                "Re\u{301}sume\u{301}/b.txt"
            } else {
                "Re\u{301}sume\u{301} (1)/b.txt"
            },
            b"decomposed parent",
        ),
    ];
    for (original, output, contents) in expected {
        assert_eq!(
            std::fs::read(target.0.join(output)).unwrap(),
            contents,
            "{output}"
        );
        assert_eq!(
            done.details
                .iter()
                .any(|d| d.original_name.as_deref() == Some(original) && d.name == output),
            original != output,
            "{original}"
        );
    }
    if !case {
        assert!(!target.0.join("Docs/second.txt").exists());
        assert!(
            done.details
                .iter()
                .any(|d| d.original_name.as_deref() == Some("docs") && d.name == "docs (1)")
        );
    }
    if !unicode {
        assert!(!target.0.join("Résumé/b.txt").exists());
    }

    let repeat = Target(target.0.join("overwrite-check"));
    std::fs::create_dir(&repeat.0).unwrap();
    let case = distinct_names(&repeat, "CaseProbe", "caseprobe");
    std::fs::create_dir(repeat.0.join("Docs")).unwrap();
    std::fs::write(repeat.0.join("Docs/first.txt"), b"old first branch").unwrap();
    let mut options = repeat.options();
    options.conflict = ConflictPolicy::Overwrite;
    let done = execute(&a, options, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(
        std::fs::read(repeat.0.join("Docs/first.txt")).unwrap(),
        b"first branch"
    );
    assert!(!repeat.0.join("Docs/second.txt").exists());
    let other = if case { "docs" } else { "docs (1)" };
    assert_eq!(
        std::fs::read(repeat.0.join(other).join("second.txt")).unwrap(),
        b"second branch"
    );
}

#[test]
fn special_punctuation_preserves_or_renames_files_and_directory_trees() {
    let a = archive("special_names.zip");
    let target = Target::new();
    let existing = target.0.join("rating_ (1).txt");
    std::fs::write(&existing, b"keep existing").unwrap();
    let win32 = cfg!(windows);
    let mut options = target.options();
    // A forced replacement must not inherit permission to overwrite its fallback name.
    options.conflict = ConflictPolicy::Overwrite;
    let done = execute(&a, options, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(done.committed_files, 5);
    assert_eq!(done.skipped_files, 0);
    assert_eq!(std::fs::read(existing).unwrap(), b"keep existing");
    let expected: [(&str, &str, &[u8]); 5] = [
        ("rating?.txt", "rating_ (2).txt", b"question"),
        ("rating*.txt", "rating_ (3).txt", b"asterisk"),
        ("rating_.txt", "rating_.txt", b"original underscore"),
        (
            "Album?|/photo<1>.txt",
            "Album__ (1)/photo_1_.txt",
            b"angle brackets",
        ),
        ("Album__/\"label\".txt", "Album__/_label_.txt", b"quotes"),
    ];
    for (original, replacement, bytes) in expected {
        let output = if win32 { replacement } else { original };
        assert_eq!(
            std::fs::read(target.0.join(output)).unwrap(),
            bytes,
            "{output}"
        );
        assert_eq!(
            done.details
                .iter()
                .any(|row| row.original_name.as_deref() == Some(original) && row.name == output),
            original != output,
            "{original}"
        );
    }
    let branch = if win32 { "Album__ (1)" } else { "Album?|" };
    assert_eq!(std::fs::read_dir(target.0.join(branch)).unwrap().count(), 1);
    assert_eq!(
        std::fs::read_dir(target.0.join("Album__")).unwrap().count(),
        1
    );
    assert_eq!(
        done.details
            .iter()
            .any(|row| row.original_name.as_deref() == Some("Album?|") && row.name == branch),
        win32,
    );
    let cancel = Cancellation::default();
    assert!(a.export_manifest(&target.options(), &cancel).is_err());
    let names = a
        .resolve_members(&["Album?|".into()], &[], &cancel)
        .unwrap();
    assert_eq!(names.len(), 1);
    let target = Target::new();
    let mut opts = target.options();
    opts.all = false;
    opts.selected = names;
    let done = execute(&a, opts, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    let path = if win32 {
        "Album__/photo_1_.txt"
    } else {
        "Album?|/photo<1>.txt"
    };
    assert_eq!(
        std::fs::read(target.0.join(path)).unwrap(),
        b"angle brackets"
    );
}

#[test]
fn unsafe_plans_create_nothing() {
    let target = Target::new();
    let a = archive("unsafe.zip");
    assert!(
        a.extraction_job(target.options(), &Cancellation::default())
            .is_err()
    );
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}
#[test]
fn source_replacement_after_planning_invalidates_task_before_destination_creation() {
    let target = Target::new();
    let source = Target::new();
    let path = source.0.join("source.zip");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/stored.zip"),
        &path,
    )
    .unwrap();
    let a = Archive::open(&path, &Cancellation::default()).unwrap();
    let job = a
        .extraction_job(target.options(), &Cancellation::default())
        .unwrap();
    std::fs::rename(&path, source.0.join("old.zip")).unwrap();
    std::fs::write(&path, b"changed").unwrap();
    let mut last = None;
    run(job, 1, &Control::default(), &mut |s| last = Some(s));
    assert_eq!(last.unwrap().error, "source_changed");
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}
#[test]
fn commit_cancellation_has_explicit_linearization_and_never_claims_rollback() {
    let c = Control::default();
    assert!(c.cancel());
    assert_eq!(c.begin_commit(), Err("cancelled"));
    let c = Control::default();
    c.begin_commit().unwrap();
    assert!(c.cancel());
    assert_eq!(c.end_commit(true), Err("cancelled"));
    let c = Control::default();
    c.begin_commit().unwrap();
    c.end_commit(true).unwrap();
    assert!(!c.cancel());
    c.complete().unwrap();
    let target = Target::new();
    let a = archive("tree.zip");
    let c = Control::default();
    let done = execute(&a, target.options(), &c, |s| {
        if s.committed_files > 0 && !s.status.terminal() {
            c.cancel();
        }
    });
    assert_eq!(done.status, Status::Cancelled);
    assert_eq!(done.committed_files, 1);
    assert!(target.0.join("照片/说明.txt").is_file());
    assert!(!target.0.join("data.bin").exists());
}

#[test]
fn partial_disk_full_write_never_replaces_an_existing_destination() {
    let target = Target::new();
    let a = archive("deflate.zip");
    let path = target.0.join("说明.txt");
    std::fs::write(&path, b"old safe bytes").unwrap();
    let mut options = target.options();
    options.conflict = ConflictPolicy::Overwrite;
    execute::inject_disk_full(Some(2));
    let done = execute(&a, options, &Control::default(), |_| {});
    execute::inject_disk_full(None);
    assert_eq!(done.error, "disk_full");
    assert_eq!(done.written_bytes, 2);
    assert_eq!(done.committed_files, 0);
    assert_eq!(std::fs::read(path).unwrap(), b"old safe bytes");
    assert!(!done.cleanup_warning);
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 1);
}
#[test]
fn source_changed_at_commit_boundary_preserves_existing_destination() {
    let target = Target::new();
    let source = Target::new();
    let path = source.0.join("source.zip");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/deflate.zip"),
        &path,
    )
    .unwrap();
    let a = Archive::open(&path, &Cancellation::default()).unwrap();
    std::fs::write(target.0.join("说明.txt"), b"old safe bytes").unwrap();
    let mut options = target.options();
    options.conflict = ConflictPolicy::Overwrite;
    let done = execute(&a, options, &Control::default(), |s| {
        if s.status == Status::Committing {
            std::fs::write(&path, b"changed before publication").unwrap();
        }
    });
    assert_eq!(done.error, "source_changed");
    assert_eq!(done.committed_files, 0);
    assert_eq!(
        std::fs::read(target.0.join("说明.txt")).unwrap(),
        b"old safe bytes"
    );
    assert!(!done.cleanup_warning);
}

#[test]
fn every_terminal_outcome_rejects_late_control_requests() {
    for (fixture, status) in [
        ("deflate.zip", Status::Succeeded),
        ("crc_bad.zip", Status::Failed),
    ] {
        let target = Target::new();
        let a = archive(fixture);
        let c = Control::default();
        let done = execute(&a, target.options(), &c, |_| {});
        assert_eq!(done.status, status);
        assert!(!c.cancel());
    }
    let target = Target::new();
    let a = archive("deflate.zip");
    let c = Control::default();
    c.cancel();
    let done = execute(&a, target.options(), &c, |_| {});
    assert_eq!(done.status, Status::Cancelled);
    assert!(!c.cancel());
}

#[test]
fn declared_links_have_explicit_diagnostic_before_output_admission() {
    let target = Target::new();
    let mut a = archive("stored.zip");
    let entries = Arc::make_mut(&mut a.rows);
    entries[0].link = true;
    entries[0].warning = true;
    assert!(matches!(
        a.extraction_job(target.options(), &Cancellation::default()),
        Err("unsupported_link")
    ));
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn app_zip_same_folder_is_a_normal_directory_containing_the_real_bundle() {
    let source = Target::new();
    let path = source.0.join("xdzip-0.1.2-macos-arm64.app.zip");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/unix_bundle.zip"),
        &path,
    )
    .unwrap();
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    assert_eq!(archive.output_folder(), "xdzip-0.1.2-macos-arm64");
    let target = Target::new();
    let mut options = target.options();
    options.create_folder = true;
    let done = execute(&archive, options, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    let folder = target.0.join("xdzip-0.1.2-macos-arm64");
    assert_eq!(Path::new(&done.target), folder);
    assert!(!target.0.join("xdzip-0.1.2-macos-arm64.app").exists());
    let app = folder.join("Demo.app/Contents");
    assert!(app.join("MacOS/demo").is_file());
    assert_eq!(
        std::fs::read_link(app.join("Frameworks/F.framework/Versions/Current")).unwrap(),
        Path::new("A")
    );
}

#[cfg(unix)]
#[test]
fn unix_bundle_links_and_safe_executable_modes_are_restored_after_regular_files() {
    use std::os::unix::fs::PermissionsExt;
    let target = Target::new();
    let a = archive("unix_bundle.zip");
    let done = execute(&a, target.options(), &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(done.committed_files, 7);
    assert_eq!(done.decoded_bytes, done.declared_bytes);
    assert_eq!(done.written_bytes, done.committed_bytes);
    let app = target.0.join("Demo.app/Contents");
    assert_eq!(
        std::fs::metadata(app.join("MacOS/demo"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o755
    );
    assert_eq!(
        std::fs::metadata(app.join("Resources/info.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o644
    );
    let framework = app.join("Frameworks/F.framework");
    assert_eq!(
        std::fs::read_link(framework.join("Versions/Current")).unwrap(),
        Path::new("A")
    );
    assert_eq!(
        std::fs::read_link(framework.join("F")).unwrap(),
        Path::new("Versions/Current/F")
    );
    assert_eq!(
        std::fs::read(framework.join("F")).unwrap(),
        b"owned library\n"
    );
    assert_eq!(
        std::fs::read(framework.join("Resources/info")).unwrap(),
        b"resource"
    );
    assert!(!done.cleanup_warning);
}

#[test]
fn hostile_or_incomplete_link_graphs_are_rejected_before_any_output() {
    for name in [
        "link_absolute.zip",
        "link_parent.zip",
        "link_backslash.zip",
        "link_ambiguous_name.zip",
        "link_empty.zip",
        "link_nul.zip",
        "link_dangling.zip",
        "link_cycle.zip",
        "link_device.zip",
        "link_parent_write.zip",
        "link_cycle_pair.zip",
        "link_large.zip",
        "link_crc.zip",
    ] {
        let target = Target::new();
        let a = archive(name);
        let result = a.extraction_job(target.options(), &Cancellation::default());
        if cfg!(unix) && name == "link_ambiguous_name.zip" {
            assert!(matches!(result, Err("ambiguous_name")));
        } else {
            assert!(result.is_err(), "{name}");
        }
        assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn bundle_conflicts_and_partial_selections_do_not_publish_broken_links() {
    let a = archive("link_renames.zip");
    for policy in [
        ConflictPolicy::Ask,
        ConflictPolicy::Skip,
        ConflictPolicy::Overwrite,
    ] {
        let target = Target::new();
        let occupied = target.0.join("primary?.txt");
        std::fs::write(&occupied, b"preserve").unwrap();
        let mut options = target.options();
        options.conflict = policy;
        let done = execute(&a, options, &Control::default(), |_| {});
        assert_eq!(done.error, "output_conflict");
        assert_eq!(done.committed_files, 0);
        assert_eq!(std::fs::read(&occupied).unwrap(), b"preserve");
        assert!(!target.0.join("viewer").exists());
    }
    let target = Target::new();
    let mut options = target.options();
    options.all = false;
    options.selected = vec![a.rows.iter().find(|e| e.link).unwrap().id.get().to_string()];
    assert!(matches!(
        a.extraction_job(options, &Cancellation::default()),
        Err("unsupported_link")
    ));
}

#[cfg(unix)]
#[test]
fn native_links_reach_the_same_contents_before_and_after_renaming() {
    use std::fs;
    let a = archive("link_renames.zip");
    for conflicts in [false, true] {
        let target = Target::new();
        if conflicts {
            fs::write(target.0.join("primary?.txt"), b"original host file").unwrap();
            fs::write(target.0.join("entry"), b"original host entry").unwrap();
            fs::create_dir(target.0.join("assets")).unwrap();
            fs::write(target.0.join("assets/old.txt"), b"original host directory").unwrap();
        }
        let mut options = target.options();
        options.conflict = ConflictPolicy::Rename;
        let done = execute(&a, options, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded, "{}", done.error);
        assert_eq!(done.committed_files, 9);
        assert_eq!(done.skipped_files, 0);
        let (entry, file, dir) = if conflicts {
            ("entry (1)", "primary? (1).txt", "assets (1)")
        } else {
            ("entry", "primary?.txt", "assets")
        };
        for link in [entry, "viewer", "via", "directory-view/pointer"] {
            assert_eq!(
                fs::read(target.0.join(link)).unwrap(),
                b"owned primary",
                "{link}"
            );
        }
        assert_eq!(
            fs::read(target.0.join("mount/local")).unwrap(),
            b"owned asset"
        );
        assert_eq!(
            fs::read_link(target.0.join(entry)).unwrap(),
            Path::new(file)
        );
        assert_eq!(
            fs::read_link(target.0.join("mount")).unwrap(),
            Path::new(dir)
        );
        assert_eq!(
            fs::read_link(target.0.join(dir).join("local")).unwrap(),
            Path::new("data.txt")
        );
        if conflicts {
            assert_eq!(
                fs::read(target.0.join("primary?.txt")).unwrap(),
                b"original host file"
            );
            assert_eq!(
                fs::read(target.0.join("entry")).unwrap(),
                b"original host entry"
            );
            assert_eq!(
                fs::read(target.0.join("assets/old.txt")).unwrap(),
                b"original host directory"
            );
            for (original, output) in [("primary?.txt", file), ("assets", dir), ("entry", entry)] {
                assert!(
                    done.details
                        .iter()
                        .any(|d| d.original_name.as_deref() == Some(original) && d.name == output)
                );
            }
        } else {
            assert_eq!(
                fs::read_link(target.0.join("viewer")).unwrap(),
                Path::new("entry")
            );
            assert_eq!(
                fs::read_link(target.0.join("via")).unwrap(),
                Path::new("mount/../primary?.txt")
            );
            assert!(done.details.iter().all(|d| d.original_name.is_none()));
        }
    }
}

#[cfg(not(unix))]
#[test]
fn unix_links_fail_explicitly_without_windows_privilege_or_file_substitution() {
    let target = Target::new();
    assert!(matches!(
        archive("unix_bundle.zip").extraction_job(target.options(), &Cancellation::default()),
        Err("unsupported_link")
    ));
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}

#[test]
#[ignore = "Run with an explicitly generated XDZIP_LARGE_INDEX_FIXTURE"]
fn million_record_product_index_and_selected_safe_output() {
    use crate::query::QueryRequest;
    use std::io::{Seek, SeekFrom, Write};
    let path = std::path::PathBuf::from(
        std::env::var_os("XDZIP_LARGE_INDEX_FIXTURE").expect("owned fixture required"),
    );
    let control = Cancellation::default();
    let mut archive = Archive::open(&path, &control).unwrap();
    assert_eq!(archive.len(), 1_000_000);
    assert!(archive.rows.is_empty());
    assert!(archive.index_disk_bytes() > 0);
    let report: serde_json::Value =
        serde_json::from_slice(&archive.analyze(&control).unwrap()).unwrap();
    assert_eq!(report["records"], 1_000_000);
    assert_eq!(report["total"]["files"], 1_000_000);
    assert_eq!(report["total"]["size"], 0);
    assert!(report["total"]["ratio_percent"].is_null());
    assert_eq!(report["duplicate_groups"], 0);
    assert_eq!(report["largest"].as_array().unwrap().len(), 20);
    assert!(archive.rows.is_empty());
    let mut previous = 0;
    let mut updates = 0;
    let mut terminal = None;
    crate::checking::run(
        archive.check_job(&control).unwrap(),
        1,
        &Control::default(),
        &mut |s| {
            assert_eq!(s.physical_records, 1_000_000);
            assert!(s.verified_records >= previous);
            assert_eq!((s.written_bytes, s.committed_bytes), (0, 0));
            previous = s.verified_records;
            if s.status.terminal() {
                terminal = Some(s);
            } else if previous > 0 {
                updates += 1;
            }
        },
    );
    let checked = terminal.unwrap();
    assert_eq!(checked.status, Status::Succeeded, "{}", checked.error);
    assert_eq!(
        (checked.verified_files, checked.verified_records),
        (1_000_000, 1_000_000)
    );
    assert_eq!(checked.details.len(), 128);
    assert_eq!(checked.omitted_details, 1_000_000 - 128);
    assert!(updates > 0);
    // The directory must not be reread once for each metadata page.
    assert!(checked.read_bytes < 3 * std::fs::metadata(&path).unwrap().len());
    let first = archive
        .query_page(
            QueryRequest {
                directory: "",
                text: "",
                sort: 2,
                offset: 0,
                expected: None,
                generation: 1,
            },
            &control,
        )
        .unwrap();
    let total = first.total;
    let key = first.key;
    let last = archive
        .query_page(
            QueryRequest {
                directory: "",
                text: "",
                sort: 2,
                offset: total as u64 - 1,
                expected: Some(key),
                generation: 1,
            },
            &control,
        )
        .unwrap();
    assert_eq!(last.rows.len(), 1);
    let target = Target::new();
    let mut options = target.options();
    options.all = false;
    options.selected = vec!["1000000".into()];
    let job = archive.extraction_job(options, &control).unwrap();
    assert!(job.subset);
    assert_eq!(job.rows.len(), 1);
    let mut result = None;
    run(job, 1, &Control::default(), &mut |snapshot| {
        result = Some(snapshot)
    });
    let result = result.unwrap();
    assert_eq!(result.status, Status::Succeeded);
    assert!(target.0.join("item-999999.txt").is_file());
    let mut options = target.options();
    options.all = true;
    assert!(matches!(
        archive.extraction_job(options, &control),
        Err("resource_limit")
    ));
    let copy = target.0.join("changed.zip");
    std::fs::copy(&path, &copy).unwrap();
    let mut changed = Archive::open(&copy, &control).unwrap();
    let mut file = std::fs::OpenOptions::new().write(true).open(&copy).unwrap();
    file.seek(SeekFrom::End(0)).unwrap();
    file.write_all(&[0]).unwrap();
    assert!(
        changed
            .query_page(
                QueryRequest {
                    directory: "",
                    text: "",
                    sort: 0,
                    offset: 0,
                    expected: None,
                    generation: 1
                },
                &control
            )
            .is_err()
    );
}

#[test]
fn shell_smart_layout_and_exclusive_wrappers_preserve_contents() {
    let a = archive("stored.zip");
    let target = Target::new();
    let mut options = target.options();
    options.shell_layout = 1;
    let first = execute(&a, options.clone(), &Control::default(), |_| {});
    assert_eq!(first.status, Status::Succeeded, "{}", first.error);
    assert_ne!(Path::new(&first.target), target.0);
    let second = execute(&a, options, &Control::default(), |_| {});
    assert_eq!(second.status, Status::Succeeded, "{}", second.error);
    assert_ne!(first.target, second.target);
    assert!(second.target.ends_with(" (2)"));
    // The complete bundle snapshot has a single implicit root directory.
    let bundle = archive("unix_bundle.zip");
    let output = Target::new();
    let mut smart = output.options();
    smart.shell_layout = 1;
    #[cfg(unix)]
    {
        let done = execute(&bundle, smart, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded, "{}", done.error);
        assert_eq!(Path::new(&done.target), output.0);
        assert!(output.0.join("Demo.app/Contents/MacOS/demo").is_file());
    }
    #[cfg(windows)]
    {
        assert!(matches!(
            bundle.extraction_job(smart, &Cancellation::default()),
            Err("unsupported_link")
        ));
        assert_eq!(std::fs::read_dir(&output.0).unwrap().count(), 0);
    }
}

#[test]
fn shell_layout_rejects_unknown_modes_and_partial_selection() {
    let a = archive("stored.zip");
    let target = Target::new();
    let mut options = target.options();
    options.shell_layout = 3;
    assert!(matches!(
        a.extraction_job(options.clone(), &Cancellation::default()),
        Err("invalid_options")
    ));
    options.shell_layout = 1;
    options.all = false;
    options.selected = vec!["1".into()];
    assert!(matches!(
        a.extraction_job(options, &Cancellation::default()),
        Err("invalid_options")
    ));
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
}

#[test]
fn extension_allowlist_matches_preview_and_never_expands_empty_input() {
    let a = archive("tree.zip");
    let root = Target::new();
    let cancel = Cancellation::default();
    assert!(OutputRules::default().with_include_only(true).is_err());
    let rules = OutputRules::parse(WriteMode::All, 0, true, "*.TXT")
        .unwrap()
        .with_include_only(true)
        .unwrap();
    let preview = a
        .output_plan(root.options(), &rules, None, &cancel)
        .unwrap();
    assert!(
        preview
            .items
            .iter()
            .any(|row| row.path == "说明.txt" && row.action == "create")
    );
    assert!(
        preview
            .items
            .iter()
            .any(|row| row.source.ends_with("data.bin") && row.action == "excluded")
    );
    let job = a
        .extraction_with_rules(root.options(), &cancel, false, &rules)
        .unwrap();
    let mut last = None;
    run(job, 1, &Control::default(), &mut |s| last = Some(s));
    assert_eq!(last.unwrap().status, Status::Succeeded);
    assert!(root.0.join("说明.txt").is_file());
    assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 1);
}

#[test]
fn preview_and_execution_share_paths_filters_and_conflict_rules() {
    let a = archive("tree.zip");
    let cancel = Cancellation::default();
    for mode in [WriteMode::All, WriteMode::Update, WriteMode::New] {
        let root = Target::new();
        let occupant = root.0.join("说明.txt");
        std::fs::write(&occupant, b"old").unwrap();
        let mut options = root.options();
        options.conflict = ConflictPolicy::Rename;
        let rules = OutputRules::parse(mode, 0, true, "*.BIN").unwrap();
        let preview = a
            .output_plan(options.clone(), &rules, None, &cancel)
            .unwrap();
        assert_eq!(preview.blocked, 0, "{mode:?} {:?}", preview.items);
        assert!(preview.conflicts > 0);
        assert!(
            preview
                .items
                .iter()
                .any(|r| r.action == "excluded" && r.source.ends_with("data.bin"))
        );
        assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 1);
        assert_eq!(std::fs::read(&occupant).unwrap(), b"old");
        let expected = match mode {
            WriteMode::All => "rename",
            WriteMode::Update => "overwrite",
            WriteMode::New => "skip",
        };
        assert!(
            preview
                .items
                .iter()
                .any(|r| r.source.ends_with("说明.txt") && r.action == expected)
        );
        let job = a
            .extraction_with_rules(options, &cancel, false, &rules)
            .unwrap();
        let mut last = None;
        run(job, 1, &Control::default(), &mut |s| last = Some(s));
        let done = last.unwrap();
        assert_eq!(done.status, Status::Succeeded, "{}", done.error);
        assert_eq!(
            std::fs::read(&occupant).unwrap() == b"old",
            mode != WriteMode::Update
        );
        for item in preview
            .items
            .iter()
            .filter(|i| matches!(i.action, "create" | "rename" | "overwrite"))
        {
            assert!(root.0.join(&item.path).is_file(), "{}", item.path);
        }
        assert!(!root.0.join("data.bin").exists());
        assert!(!root.0.join("照片").exists());
    }
}
#[test]
fn preview_expands_virtual_directories_without_creating_any_output() {
    let a = archive("tree.zip");
    let cancel = Cancellation::default();
    let target = Target::new();
    let mut options = target.options();
    options.all = false;
    options.selected = vec![format!(
        "d{}",
        a.directories()
            .unwrap()
            .iter()
            .find(|d| d.name == "照片")
            .unwrap()
            .id
    )];
    options.target = target.0.join("future").to_string_lossy().into_owned();
    let mut report = a
        .output_plan(options.clone(), &OutputRules::default(), None, &cancel)
        .unwrap();
    assert!(report.items.iter().any(|r| r.path == "照片" && r.directory));
    assert!(report.items.iter().any(|r| r.path == "照片/说明.txt"));
    report.available = None;
    assert!(!report.insufficient());
    report.available = Some(0);
    assert!(report.insufficient());
    let stripped = a
        .output_plan(
            options.clone(),
            &OutputRules::parse(WriteMode::All, 1, false, "").unwrap(),
            None,
            &cancel,
        )
        .unwrap();
    assert!(stripped.items.iter().any(|r| r.path == "说明.txt"));
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
    options.selected = vec!["1".into(); 100_001];
    assert_eq!(
        a.output_plan(options, &OutputRules::default(), None, &cancel)
            .unwrap_err(),
        "invalid_options"
    );
    assert!(OutputRules::parse(WriteMode::All, 64, false, "").is_err());
    assert!(OutputRules::parse(WriteMode::All, 1, true, "").is_err());
}

#[test]
fn preview_covers_large_selection_and_rechecks_after_changes() {
    let cancel = Cancellation::default();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/pages.zip");
    let archive = Archive::open(&path, &cancel).unwrap();
    let target = Target::new();
    let mut options = target.options();
    options.all = false;
    options.selected = archive
        .rows
        .iter()
        .take(200)
        .map(|e| e.id.get().to_string())
        .collect();
    let rules = OutputRules::parse(WriteMode::New, 0, true, "").unwrap();
    let plan = archive
        .output_plan(options.clone(), &rules, None, &cancel)
        .unwrap();
    assert_eq!(plan.entries, 200);
    assert_eq!(plan.items.len(), 200);
    let file = target.0.join(&plan.items[0].path);
    let job = archive
        .extraction_with_rules(options, &cancel, false, &rules)
        .unwrap();
    std::fs::write(&file, b"added after preview").unwrap();
    let mut last = None;
    run(job, 1, &Control::default(), &mut |s| last = Some(s));
    let done = last.unwrap();
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(done.skipped_files, 1);
    assert_eq!(std::fs::read(&file).unwrap(), b"added after preview");
}

#[test]
fn retry_uses_physical_progress_after_history_overflows() {
    let cancel = Cancellation::default();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zip/pages.zip");
    let archive = Archive::open(&path, &cancel).unwrap();
    let first = Target::new();
    let second = Target::new();
    let mut options = first.options();
    options.all = false;
    options.selected = archive
        .rows
        .iter()
        .take(200)
        .map(|e| e.id.get().to_string())
        .collect();
    let rules = OutputRules::parse(WriteMode::New, 0, true, "").unwrap();
    let job = archive
        .extraction_with_rules(options, &cancel, false, &rules)
        .unwrap();
    let paths: Vec<_> = job.planned.iter().map(|p| p.path.display()).collect();
    std::fs::write(first.0.join(&paths[0]), b"skip").unwrap();
    let control = Control::default();
    let mut last = None;
    run(job, 1, &control, &mut |s| {
        if s.status == Status::Committing && s.committed_files == 135 {
            control.cancel();
        }
        last = Some(s)
    });
    let done = last.unwrap();
    assert_eq!(done.status, Status::Cancelled);
    assert!(done.omitted_details > 0);
    assert_eq!(done.skipped_files, 1);
    assert_eq!(done.committed_files, 136);
    assert_eq!(done.retry_count(), 63);
    let retry = done.retry.unwrap();
    let moved = retry
        .prepare(&archive, second.options().target, None, &cancel)
        .unwrap();
    let mut last = None;
    let control = Control::default();
    run(moved, 2, &control, &mut |s| {
        if s.status == Status::Committing && s.committed_files == 9 {
            control.cancel();
        }
        last = Some(s);
    });
    let interrupted = last.unwrap();
    assert_eq!(interrupted.status, Status::Cancelled);
    assert_eq!((interrupted.files, interrupted.retry_count()), (63, 53));
    let resumed = interrupted
        .retry
        .unwrap()
        .prepare(&archive, String::new(), None, &cancel)
        .unwrap();
    let mut last = None;
    run(resumed, 3, &Control::default(), &mut |s| last = Some(s));
    let result = last.unwrap();
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(
        (result.files, result.committed_files, result.retry_count()),
        (53, 53, 0)
    );
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(first.0.join(path).exists(), i < 137);
        assert_eq!(second.0.join(path).exists(), i >= 137);
    }
    assert_eq!(std::fs::read(first.0.join(&paths[0])).unwrap(), b"skip");
}

#[test]
fn retry_binds_the_new_destination_before_queueing() {
    let archive = archive("deflate.zip");
    let first = Target::new();
    let second = Target::new();
    let control = Control::default();
    control.cancel();
    let cancelled = execute(&archive, first.options(), &control, |_| {});
    let retry = cancelled.retry.unwrap();
    let selected = second.0.join("output");
    std::fs::create_dir(&selected).unwrap();
    let job = retry
        .prepare(
            &archive,
            selected.to_string_lossy().into_owned(),
            None,
            &Cancellation::default(),
        )
        .unwrap();
    std::fs::rename(&selected, second.0.join("original")).unwrap();
    std::fs::create_dir(&selected).unwrap();
    let mut last = None;
    run(job, 2, &Control::default(), &mut |s| last = Some(s));
    let result = last.unwrap();
    assert_eq!(result.error, "target_changed");
    assert_eq!(result.committed_files, 0);
    assert_eq!(std::fs::read_dir(&selected).unwrap().count(), 0);
}

#[test]
fn retry_reuses_verified_directory_and_rejects_a_changed_source() {
    let cancel = Cancellation::default();
    let input = Target::new();
    let path = input.0.join("work.zip");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/tree.zip"),
        &path,
    )
    .unwrap();
    let a = Archive::open(&path, &cancel).unwrap();
    let target = Target::new();
    let mut options = target.options();
    options.conflict = ConflictPolicy::Rename;
    options.shell_layout = 2;
    execute::inject_disk_full(Some(1));
    let done = execute(&a, options, &Control::default(), |_| {});
    execute::inject_disk_full(None);
    assert_eq!(done.error, "disk_full");
    let retry = done.retry.unwrap();
    let job = retry.prepare(&a, String::new(), None, &cancel).unwrap();
    let mut last = None;
    run(job, 2, &Control::default(), &mut |s| last = Some(s));
    let result = last.unwrap();
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(done.target, result.target);
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 1);
    assert!(Path::new(&result.target).join("照片/说明.txt").exists());
    assert!(!Path::new(&result.target).join("照片 (1)").exists());
    std::fs::write(&path, b"changed").unwrap();
    assert!(matches!(
        retry.prepare(&a, String::new(), None, &cancel),
        Err("source_changed")
    ));
}

#[test]
#[ignore = "generated by scripts/probe-large-index.py --batch-fixture"]
fn disk_iteration_zip_across_batch_retry() {
    let source = PathBuf::from(std::env::var_os("XDZIP_BATCH_FIXTURE").unwrap());
    let cancel = Cancellation::default();
    let archive = Archive::open(&source, &cancel).unwrap();
    assert!(archive.rows.is_empty());
    let target = Target::new();
    let mut options = target.options();
    options.all = false;
    options.selected = vec!["1".into()];
    options.conflict = ConflictPolicy::Rename;
    let report = archive
        .output_plan(
            options.clone(),
            &OutputRules::default().with_large_zip(),
            None,
            &cancel,
        )
        .unwrap();
    assert_eq!(
        (
            report.entries,
            report.batches,
            report.conflicts,
            report.declared,
            report.capacity
        ),
        (100003, 2, 1, 19, "batch")
    );
    assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
    let rules = OutputRules::default().with_batches();
    assert!(matches!(
        archive.extraction_with_rules(
            options.clone(),
            &cancel,
            false,
            &rules.clone().with_large_zip()
        ),
        Err("invalid_options")
    ));
    let job = archive
        .extraction_with_rules(options, &cancel, false, &rules)
        .unwrap();
    let ctrl = Control::default();
    let mut last = None;
    run(job, 1, &ctrl, &mut |s| {
        assert_eq!((s.files, s.declared_bytes, s.batch_count), (4, 19, 2));
        if s.batch_index == 2 && s.committed_files == 1 {
            ctrl.cancel();
        }
        last = Some(s);
    });
    let stopped = last.unwrap();
    assert_eq!(stopped.status, Status::Cancelled, "{}", stopped.error);
    assert_eq!(
        (stopped.physical_records, stopped.batch_processed),
        (100003, 100000)
    );
    assert_eq!((stopped.committed_files, stopped.retry_count()), (1, 3));
    let retry = stopped.retry.unwrap();
    let job = retry
        .prepare(&archive, String::new(), None, &cancel)
        .unwrap();
    let mut last = None;
    run(job, 2, &Control::default(), &mut |s| last = Some(s));
    let result = last.unwrap();
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(
        (
            result.committed_files,
            result.committed_bytes,
            result.batch_index
        ),
        (3, 14, 2)
    );
    let dir = target.0.join("docs");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4);
    for (file, expected) in [
        ("a.txt", "first"),
        ("a (1).txt", "original"),
        ("a (2).txt", "second"),
        ("empty.txt", ""),
    ] {
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), expected);
    }
}

#[test]
#[ignore = "generated by scripts/probe-large-index.py --format tar --count 100001"]
fn disk_iteration_tar_queries_keep_physical_selection() {
    use crate::query::QueryRequest;
    let path = PathBuf::from(std::env::var_os("XDZIP_LARGE_TAR_FIXTURE").unwrap());
    let ctrl = Cancellation::default();
    let local = Target::new();
    let copy = local.0.join(path.file_name().unwrap());
    std::fs::copy(&path, &copy).unwrap();
    let mut a = Archive::open(&copy, &ctrl).unwrap();
    assert_eq!(a.len(), 100001);
    assert!(a.rows.is_empty() && a.index_disk_bytes() > 0);
    assert_eq!(a.entry(100001).unwrap().format, a.format);
    assert_eq!(
        a.entry(100001).unwrap().display_name,
        "目录/item-100000.txt"
    );
    let page = a
        .query_page(
            QueryRequest {
                directory: "",
                text: "",
                sort: 0,
                offset: 0,
                expected: None,
                generation: 1,
            },
            &ctrl,
        )
        .unwrap();
    assert_eq!(page.total, 99001);
    let end = a
        .query_page(
            QueryRequest {
                directory: "",
                text: "",
                sort: 0,
                offset: 99000,
                expected: Some(page.key),
                generation: 1,
            },
            &ctrl,
        )
        .unwrap();
    assert_eq!(end.rows.len(), 1);
    assert_eq!(end.rows[0].path(), "item-099999.txt");
    let ordered = a
        .query_page(
            QueryRequest {
                directory: "",
                text: "item-09999",
                sort: 2,
                offset: 0,
                expected: None,
                generation: 2,
            },
            &ctrl,
        )
        .unwrap();
    assert_eq!(ordered.rows[0].path(), "item-099999.txt");
    assert_eq!(ordered.rows[1].path(), "item-099998.txt");
    let hit = a
        .query_page(
            QueryRequest {
                directory: "",
                text: "item-099999",
                sort: 2,
                offset: 0,
                expected: None,
                generation: 3,
            },
            &ctrl,
        )
        .unwrap();
    assert_eq!(hit.total, 1);
    let k = hit.key;
    let range = format!(
        "q{}.{}.{}:0:0",
        k.query.get(),
        k.generation.get(),
        k.revision.get()
    );
    assert_eq!(
        a.resolve_query_selectors(&[range], &ctrl).unwrap(),
        ["100000"]
    );
    assert!(matches!(
        a.extraction_job(Target::new().options(), &ctrl),
        Err("resource_limit")
    ));
    ctrl.cancel();
    assert!(
        a.query_page(
            QueryRequest {
                directory: "",
                text: "",
                sort: 0,
                offset: 0,
                expected: None,
                generation: 3
            },
            &ctrl
        )
        .is_err()
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(&copy)
        .unwrap()
        .set_len(std::fs::metadata(&copy).unwrap().len() + 1)
        .unwrap();
    assert!(matches!(
        a.entry(100001),
        Err(xdzip_codec_api::ScanError::SourceChanged)
    ));
}

#[test]
fn indexed_batch_enforces_aggregate_limits_and_revalidates_both_ends() {
    let target = Target::new();
    let source = Target::new();
    let path = source.0.join("source.zip");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/tree.zip"),
        &path,
    )
    .unwrap();
    let ctrl = Cancellation::default();
    let mut zip = Archive::open(&path, &ctrl).unwrap();
    let mut builder = crate::disk_index::Builder::new().unwrap();
    for entry in zip.rows.iter() {
        let mut row = entry.clone();
        if !row.directory {
            row.size = MAX_FILE_BYTES;
            row.packed_size = row.size;
        }
        builder.push(&row).unwrap();
    }
    zip.disk = Some(builder.finish().unwrap());
    let rules = OutputRules::default().with_batches();
    assert!(matches!(
        zip.extraction_with_rules(target.options(), &ctrl, false, &rules),
        Err("task_quota")
    ));
    let mut builder = crate::disk_index::Builder::new().unwrap();
    for entry in zip.rows.iter() {
        builder.push(entry).unwrap();
    }
    zip.disk = Some(builder.finish().unwrap());
    zip.rows = Arc::default();
    let cancelled = Cancellation::default();
    cancelled.cancel();
    assert!(matches!(
        zip.extraction_with_rules(target.options(), &cancelled, false, &rules),
        Err("cancelled")
    ));
    for error in ["target_changed", "source_changed"] {
        let mut job = zip
            .extraction_with_rules(target.options(), &ctrl, false, &rules)
            .unwrap();
        if error == "target_changed" {
            job.target_identity =
                Some(xdzip_io::Grant::for_creation(&source.0).unwrap().identity());
        } else {
            std::fs::rename(&path, source.0.join("old.zip")).unwrap();
            std::fs::write(&path, b"changed").unwrap();
        }
        let mut last = None;
        run(job, 1, &Control::default(), &mut |s| last = Some(s));
        assert_eq!(last.unwrap().error, error);
        assert_eq!(std::fs::read_dir(&target.0).unwrap().count(), 0);
    }
}
