// crates/xdzip-runtime/src/updating/tests.rs

use super::*;
use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
};
use xdzip_codec_api::Format;
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir()
            .join("xdzip-update-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(path.join("inputs/资料/空目录")).unwrap();
        fs::create_dir(path.join("add")).unwrap();
        fs::write(path.join("inputs/资料/原文件.txt"), b"original bytes").unwrap();
        fs::write(path.join("add/新文件.txt"), b"new bytes").unwrap();
        Self(path)
    }
    fn archive(&self, extension: &str) -> PathBuf {
        let name = format!("archive.{extension}");
        let path = self.0.join(&name);
        let options = creation::Options {
            exclusions: Default::default(),
            inputs: vec![self.0.join("inputs/资料").to_string_lossy().into()],
            target: self.0.to_string_lossy().into(),
            name,
            method: match extension {
                "tar" => 0,
                "7z" => 32,
                "lzh" => 259,
                "iso" => 260,
                _ => 8,
            },
            level: if extension == "iso" { 0 } else { 6 },
            conflict: ConflictPolicy::Ask,
            sha256_manifest: false,
            volume_bytes: 0,
            solid: false,
            encrypt_headers: false,
            password: None,
        };
        let mut result = None;
        creation::run(
            creation::Job {
                target_identity: None,
                input_selection: None,
                options,
            },
            1,
            &Control::default(),
            &mut |s| {
                if s.status.terminal() {
                    result = Some(s);
                }
            },
        );
        let result = result.unwrap();
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        path
    }
    fn job(&self, archive: &Archive, directory: &str, conflict: ConflictPolicy) -> Job {
        archive
            .update_job(
                Options {
                    inputs: vec![self.0.join("add/新文件.txt").to_string_lossy().into()],
                    directory: directory.into(),
                    conflict,
                },
                &Cancellation::default(),
            )
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn execute(job: Job, control: &Control, mut hook: impl FnMut(&Snapshot)) -> Snapshot {
    let mut result = None;
    run(job, 2, control, &mut |s| {
        hook(&s);
        if s.status.terminal() {
            result = Some(s);
        }
    });
    result.unwrap()
}

#[test]
fn replace_text_preserves_the_entry_name_and_verifies_the_new_bytes() {
    exercise_text_replacement(&["zip", "tar", "tar.gz"]);
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn native_text_replacement_verifies_the_new_bytes() {
    exercise_text_replacement(&["7z", "lzh", "iso"]);
}

fn exercise_text_replacement(extensions: &[&str]) {
    for &extension in extensions {
        let fixture = Fixture::new();
        let path = fixture.archive(extension);
        let cancel = Cancellation::default();
        let archive = Archive::open(&path, &cancel).unwrap();
        let id = archive
            .rows
            .iter()
            .find(|row| !row.directory)
            .unwrap()
            .id
            .get();
        let draft = fixture.0.join("draft");
        let bytes = b"updated text\r\n";
        fs::write(&draft, bytes).unwrap();
        let job = archive.replace_text_job(id, &draft, None, &cancel).unwrap();
        drop(archive);
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        let archive = Archive::open(&path, &cancel).unwrap();
        assert_eq!(
            archive.source.identities().unwrap()[0].encode(),
            result.replacement_identity
        );
        let row = archive.entry(result.replacement_entry).unwrap();
        assert!(row.display_name.ends_with("原文件.txt"));
        let content = archive.preview(row.id.get(), None, &cancel).unwrap();
        assert_eq!(content.bytes.as_slice(), bytes);
        assert!(
            archive
                .rows
                .iter()
                .any(|row| row.directory && row.display_name.contains("空目录"))
        );
    }
}

#[test]
fn archive_comment_round_trip_changes_only_the_zip_end_fields() {
    for (extension, wide) in [("zip", false), ("zipx", false), ("zip", true)] {
        let fixture = Fixture::new();
        // The ordinary ZIP source is valid regardless of the display extension.
        let source = fixture.archive("zip");
        let path = source.with_extension(extension);
        if path != source {
            fs::rename(&source, &path).unwrap();
        }
        #[cfg(windows)]
        if extension == "zipx" {
            // Exercise the same transaction with a shared parent and source ACL.
            for (target, permissions) in [
                (&fixture.0, "*S-1-1-0:(OI)(CI)(M)"),
                (&path, "*S-1-1-0:(M)"),
            ] {
                let acl = std::process::Command::new("icacls")
                    .arg(target)
                    .args(["/grant:r", permissions])
                    .output()
                    .unwrap();
                assert!(acl.status.success());
            }
        }
        let mut original = fs::read(&path).unwrap();
        if wide {
            let end_at = original.len() - 22;
            let mut end = original.split_off(end_at);
            assert_eq!(&end[..4], b"PK\x05\x06");
            let entries = u64::from(u16::from_le_bytes(end[10..12].try_into().unwrap()));
            let size = u64::from(u32::from_le_bytes(end[12..16].try_into().unwrap()));
            let central = u64::from(u32::from_le_bytes(end[16..20].try_into().unwrap()));
            original.extend(b"PK\x06\x06");
            original.extend(44u64.to_le_bytes());
            original.extend(45u16.to_le_bytes());
            original.extend(45u16.to_le_bytes());
            original.extend([0; 8]); // Single disk.
            for field in [entries, entries, size, central] {
                original.extend(field.to_le_bytes());
            }
            original.extend(b"PK\x06\x07");
            original.extend(0u32.to_le_bytes());
            original.extend((end_at as u64).to_le_bytes());
            original.extend(1u32.to_le_bytes());
            end[8..20].fill(0xff);
            original.extend(end);
            fs::write(&path, &original).unwrap();
        }
        let prefix = &original[..original.len() - 2];
        let cancel = Cancellation::default();
        let replacement = if wide {
            "字".repeat(usize::from(u16::MAX) / 3)
        } else {
            "Changé".into()
        };
        for (old, new) in [
            ("", "压缩包\n<文字>\t说明"),
            ("压缩包\n<文字>\t说明", replacement.as_str()),
            (replacement.as_str(), ""),
        ] {
            let archive = Archive::open(&path, &cancel).unwrap();
            let note = archive.archive_comment(&cancel).unwrap();
            assert!(note.editable);
            assert_eq!(note.text, old);
            assert_eq!(
                archive.comment_job(old.into(), &cancel).err(),
                Some("comment_unchanged")
            );
            let job = archive.comment_job(new.into(), &cancel).unwrap();
            drop(archive);
            let mut status = None;
            comment::run(job, 2, &Control::default(), &mut |snap| {
                if snap.status.terminal() {
                    status = Some(snap);
                }
            });
            let status = status.unwrap();
            assert_eq!(status.status, Status::Succeeded, "{}", status.error);
            let current = fs::read(&path).unwrap();
            assert_eq!(&current[..prefix.len()], prefix);
            assert_eq!(
                &current[prefix.len()..prefix.len() + 2],
                &(new.len() as u16).to_le_bytes()
            );
            assert_eq!(&current[prefix.len() + 2..], new.as_bytes());
        }
    }
}

#[test]
fn archive_comment_admission_and_cancel_preserve_the_source() {
    let fixture = Fixture::new();
    let path = fixture.archive("zip");
    let mut original = fs::read(&path).unwrap();
    let length_at = original.len() - 2;
    original[length_at..].copy_from_slice(&[1, 0]);
    original.push(0x82);
    fs::write(&path, &original).unwrap();
    let control = Control::default();
    let archive = Archive::open(&path, &control.cancel).unwrap();
    assert_eq!(archive.archive_comment(&control.cancel).unwrap().text, "é");
    assert!(comment::valid_archive_comment(&"字".repeat(21_845)));
    assert!(!comment::valid_archive_comment(&"字".repeat(21_846)));
    assert!(!comment::valid_archive_comment("text\u{202e}"));
    let job = archive
        .comment_job("draft".into(), &control.cancel)
        .unwrap();
    drop(archive);
    let mut status = None;
    comment::run(job, 2, &control, &mut |snap| {
        if snap.status == Status::Verifying {
            control.cancel();
        } else if snap.status.terminal() {
            status = Some(snap.status);
        }
    });
    assert_eq!(status, Some(Status::Cancelled));
    assert_eq!(fs::read(&path).unwrap(), original);

    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    original[length_at + 2] = 0;
    fs::write(&path, &original).unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    drop(file);
    assert_eq!(
        archive
            .archive_comment(&Cancellation::default())
            .unwrap_err(),
        xdzip_codec_api::ScanError::SourceChanged
    );
    assert_eq!(
        archive
            .comment_job("stale draft".into(), &Cancellation::default())
            .err(),
        Some("source_changed")
    );
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let note = archive.archive_comment(&Cancellation::default()).unwrap();
    assert!(!note.editable);
    assert_eq!(note.text, "\u{fffd}");
}

#[test]
fn archive_comment_commit_conflict_cannot_overwrite_a_changed_file() {
    use std::io::Write;
    let fixture = Fixture::new();
    let path = fixture.archive("zip");
    let control = Control::default();
    let archive = Archive::open(&path, &control.cancel).unwrap();
    let job = archive
        .comment_job("draft".into(), &control.cancel)
        .unwrap();
    drop(archive);
    let mut expected = fs::read(&path).unwrap();
    expected.extend(b"external update");
    let mut status = None;
    comment::run(job, 2, &control, &mut |snap| {
        if snap.status == Status::Committing {
            fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap()
                .write_all(b"external update")
                .unwrap();
        } else if snap.status.terminal() {
            status = Some(snap);
        }
    });
    let status = status.unwrap();
    assert_eq!(
        (status.status, status.error.as_str()),
        (Status::Failed, "source_changed")
    );
    assert_eq!(fs::read(&path).unwrap(), expected);
}

#[cfg(windows)]
#[test]
fn archive_comment_checks_replacement_on_save_and_preserves_both_links() {
    let fixture = Fixture::new();
    let path = fixture.archive("zip");
    let alias = fixture.0.join("alias.zip");
    fs::hard_link(&path, &alias).unwrap();
    let original = fs::read(&path).unwrap();
    let control = Control::default();
    let archive = Archive::open(&path, &control.cancel).unwrap();
    assert!(archive.archive_comment(&control.cancel).unwrap().editable);
    let job = archive
        .comment_job("draft".into(), &control.cancel)
        .unwrap();
    drop(archive);
    let mut result = None;
    comment::run(job, 2, &control, &mut |snap| result = Some(snap));
    let result = result.unwrap();
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "unsafe_target");
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(alias).unwrap(), original);
}

#[cfg(windows)]
#[test]
fn zip_update_preserves_the_archive_origin_zone() {
    let fixture = Fixture::new();
    let path = fixture.archive("zip");
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier:$DATA");
    let marker = b"[ZoneTransfer]\r\nZoneId=3\r\n";
    fs::write(&stream, marker).unwrap();

    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let job = fixture.job(&archive, "", ConflictPolicy::Ask);
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(fs::read(&stream).unwrap(), marker);
}

#[cfg(windows)]
#[test]
fn shared_windows_archive_supports_add_rename_move_and_delete() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("inputs/资料/目标")).unwrap();
    let path = fixture.archive("zip");
    let acl = std::process::Command::new("icacls")
        .arg(&fixture.0)
        .args(["/grant:r", "*S-1-1-0:(OI)(CI)(M)"])
        .output()
        .unwrap();
    assert!(acl.status.success());
    let acl = std::process::Command::new("icacls")
        .arg(&path)
        .args(["/grant:r", "*S-1-1-0:(M)"])
        .output()
        .unwrap();
    assert!(acl.status.success());
    let cancel = Cancellation::default();
    let archive = Archive::open(&path, &cancel).unwrap();
    let job = fixture.job(&archive, &row_id(&archive, "资料/"), ConflictPolicy::Ask);
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = Archive::open(&path, &cancel).unwrap();
    let options = edit_options(
        &archive,
        "资料/",
        &["资料/新文件.txt"],
        EntryEdit::Rename("renamed.txt".into()),
    );
    let archive = apply_entry_edit(&path, options, archive);
    let options = move_options(
        &archive,
        &["资料/renamed.txt"],
        "资料/目标/",
        ConflictPolicy::Ask,
    );
    let job = archive.move_job(options, &cancel).unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = Archive::open(&path, &cancel).unwrap();
    let options = edit_options(&archive, "资料/", &["资料/原文件.txt"], EntryEdit::Delete);
    let archive = apply_entry_edit(&path, options, archive);
    assert_eq!(
        crate::native_backend_tests::known_contents(&archive),
        BTreeMap::from([("资料/目标/renamed.txt".to_owned(), b"new bytes".to_vec())])
    );
    drop(archive);
    if let Some(output) = std::env::var_os("XDZIP_UPDATE_INTEROP_OUTPUT") {
        fs::create_dir_all(&output).unwrap();
        fs::copy(&path, PathBuf::from(output).join("shared-edited.zip")).unwrap();
    }
}

#[test]
fn three_formats_preserve_old_content_and_add_to_current_directory() {
    for extension in ["zip", "tar", "tar.gz"] {
        let f = Fixture::new();
        let path = f.archive(extension);
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let result = execute(
            f.job(&archive, "1", ConflictPolicy::Ask),
            &Control::default(),
            |_| {},
        );
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        let updated = Archive::open(&path, &Cancellation::default()).unwrap();
        assert!(
            updated
                .rows
                .iter()
                .any(|r| r.raw_name == "资料/新文件.txt".as_bytes())
        );
        assert!(
            updated
                .rows
                .iter()
                .any(|r| r.raw_name == "资料/原文件.txt".as_bytes())
        );
        assert!(
            updated
                .rows
                .iter()
                .any(|r| r.raw_name == "资料/空目录/".as_bytes())
        );
        assert_eq!(result.verified_files, 2);
        if let Some(output) = std::env::var_os("XDZIP_UPDATE_INTEROP_OUTPUT") {
            fs::create_dir_all(&output).unwrap();
            fs::copy(
                &path,
                PathBuf::from(output).join(format!("updated.{extension}")),
            )
            .unwrap();
        }
    }
}
#[test]
fn addition_review_checks_names_past_the_size_summary_limit() {
    let f = Fixture::new();
    let path = f.archive("zip");
    let cancel = Cancellation::default();
    let archive = Archive::open(&path, &cancel).unwrap();
    let mut inputs = (0..256)
        .map(|i| {
            let file = f.0.join(format!("add/file-{i}"));
            fs::write(&file, b"").unwrap();
            file.to_str().unwrap().to_owned()
        })
        .collect::<Vec<_>>();
    let last = f.0.join("add/资料");
    fs::create_dir(&last).unwrap();
    inputs.push(last.to_str().unwrap().to_owned());
    let mut options = Options {
        inputs,
        directory: String::new(),
        conflict: ConflictPolicy::Ask,
    };
    let rows = archive.inspect_addition(&options, &cancel).unwrap();
    assert_eq!(rows.len(), 257);
    assert!(
        rows[..256]
            .iter()
            .all(|r| !r.existing && !r.duplicate && !r.unavailable)
    );
    assert!(rows[256].existing && rows[256].directory_conflict);
    options.directory = "d999999".into();
    assert_eq!(
        archive.inspect_addition(&options, &cancel).unwrap_err(),
        "invalid_selection"
    );
}

#[test]
fn addition_review_classifies_exact_effective_roots_and_binds_stale_inputs() {
    let f = Fixture::new();
    let path = f.0.join("review.zip");
    let cancel = Cancellation::default();
    let entries = [
        "target/existing",
        "target/implicit/child",
        "target/Case",
        "target/é",
    ]
    .map(|name| EncodeEntry {
        name: name.to_owned(),
        directory: false,
        size: 0,
        modified_unix: 0,
    });
    let mut original = Vec::new();
    xdzip_codec_zip::ZipCodec
        .encode(
            &EmptyFiles(entries.into()),
            &mut original,
            EncodeSettings {
                solid: false,
                encrypt_headers: false,
                method: "store",
                level: 6,
                password: None,
            },
            &cancel,
            &mut |_| {},
        )
        .unwrap();
    fs::write(&path, &original).unwrap();
    let archive = Archive::open(&path, &cancel).unwrap();
    let directory = format!(
        "d{}",
        archive
            .directories
            .as_ref()
            .unwrap()
            .iter()
            .find(|d| d.path == "target/")
            .unwrap()
            .id
    );
    let relative = [
        "a/existing",
        "b/existing",
        "a/implicit",
        "c/Case",
        "a/case",
        "a/e\u{301}",
        "a/folder",
        "a/folder/existing",
        "b/missing",
        "a/.DS_Store",
        "c/twin",
        "b/twin",
    ];
    let inputs = relative
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let source = f.0.join(name);
            fs::create_dir_all(source.parent().unwrap()).unwrap();
            match i {
                3 | 6 | 10 => fs::create_dir(&source).unwrap(),
                8 => (),
                _ => fs::write(&source, b"test").unwrap(),
            }
            source.to_str().unwrap().to_owned()
        })
        .collect::<Vec<_>>();
    let mut options = Options {
        inputs,
        directory,
        conflict: ConflictPolicy::Ask,
    };
    let rows = archive.inspect_addition(&options, &cancel).unwrap();
    assert_eq!(rows.len(), relative.len());
    for row in &rows[..2] {
        assert!(row.existing && row.duplicate && !row.directory_conflict);
    }
    for row in &rows[2..4] {
        assert!(row.existing && row.directory_conflict && !row.duplicate);
    }
    for i in [4, 5, 6, 7, 9] {
        assert!(!rows[i].existing && !rows[i].duplicate && !rows[i].unavailable);
    }
    assert!(rows[8].unavailable);
    for row in &rows[10..] {
        assert!(row.duplicate && row.directory_conflict && !row.existing);
    }
    assert_eq!(fs::read(&path).unwrap(), original);
    let replacement = options.inputs[4].clone();
    options.inputs = vec![replacement.clone()];
    let receipts = archive
        .inspect_addition(&options, &cancel)
        .unwrap()
        .into_iter()
        .map(|r| r.selection.unwrap())
        .collect();
    fs::rename(&replacement, f.0.join("old")).unwrap();
    fs::write(&replacement, b"test").unwrap();
    let job = archive
        .update_selected_job(options, Some(receipts), &cancel)
        .unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "input_changed");
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn exact_addition_conflicts_refuse_all_legacy_policies_before_publication() {
    for policy in [
        ConflictPolicy::Skip,
        ConflictPolicy::Rename,
        ConflictPolicy::Overwrite,
        ConflictPolicy::Ask,
    ] {
        let f = Fixture::new();
        let path = f.archive("zip");
        let old = fs::read(&path).unwrap();
        fs::write(f.0.join("add/原文件.txt"), b"replacement").unwrap();
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let job = archive
            .update_job(
                Options {
                    inputs: ["新文件.txt", "原文件.txt"]
                        .map(|name| f.0.join("add").join(name).to_string_lossy().into())
                        .into(),
                    directory: "1".into(),
                    conflict: policy,
                },
                &Cancellation::default(),
            )
            .unwrap();
        drop(archive);
        let result = execute(job, &Control::default(), |s| {
            assert_ne!(s.status, Status::Waiting);
        });
        assert_eq!(result.status, Status::Failed);
        assert_eq!(result.error, "name_collision");
        assert_eq!(fs::read(&path).unwrap(), old);
    }
}
#[test]
fn cancel_before_commit_keeps_original_bytes_in_all_formats() {
    for extension in ["zip", "tar", "tar.gz"] {
        let f = Fixture::new();
        let path = f.archive(extension);
        let old = fs::read(&path).unwrap();
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let control = Control::default();
        let result = execute(f.job(&archive, "", ConflictPolicy::Ask), &control, |s| {
            if s.status == Status::Verifying {
                control.cancel();
            }
        });
        assert_eq!(result.status, Status::Cancelled);
        assert_eq!(fs::read(path).unwrap(), old);
    }
}
#[test]
fn changed_source_and_source_selected_as_input_never_replace_archive() {
    let f = Fixture::new();
    let path = f.archive("zip");
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let job = archive
        .update_job(
            Options {
                inputs: vec![path.to_string_lossy().into()],
                directory: "".into(),
                conflict: ConflictPolicy::Overwrite,
            },
            &Cancellation::default(),
        )
        .unwrap();
    let old = fs::read(&path).unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "protected_source");
    assert_eq!(fs::read(&path).unwrap(), old);
    let job = f.job(&archive, "", ConflictPolicy::Ask);
    fs::write(&path, b"changed source").unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "source_changed");
    assert_eq!(fs::read(path).unwrap(), b"changed source");
}
#[test]
fn export_manifest_deduplicates_parent_and_child_and_keeps_empty_directories() {
    let f = Fixture::new();
    let path = f.archive("zip");
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let options = crate::extraction::Options {
        target: f.0.to_string_lossy().into(),
        all: false,
        selected: vec!["1".into(), "3".into()],
        directory: "".into(),
        create_folder: false,
        shell_layout: 0,
        conflict: ConflictPolicy::Ask,
        allow_high_ratio: false,
    };
    let entries = archive
        .export_manifest(&options, &Cancellation::default())
        .unwrap();
    assert_eq!(entries.len(), 3);
    assert!(
        entries
            .iter()
            .any(|e| e.name == "资料/空目录" && e.directory)
    );
}

#[test]
fn corrupted_original_payload_is_never_published_as_a_successful_update() {
    let f = Fixture::new();
    let path = f.archive("zip");
    let mut bytes = fs::read(&path).unwrap();
    let name = "资料/原文件.txt".as_bytes();
    let offset = bytes
        .windows(name.len())
        .position(|part| part == name)
        .unwrap();
    let extra = u16::from_le_bytes([bytes[offset - 2], bytes[offset - 1]]) as usize;
    let payload = offset + name.len() + extra;
    bytes[payload] ^= 0xff;
    fs::write(&path, &bytes).unwrap();
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let result = execute(
        f.job(&archive, "", ConflictPolicy::Ask),
        &Control::default(),
        |_| {},
    );
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "integrity_error");
    assert_eq!(fs::read(path).unwrap(), bytes);
}

fn row_id(archive: &Archive, name: &str) -> String {
    archive
        .rows
        .iter()
        .find(|r| r.name_bytes() == name.as_bytes())
        .unwrap_or_else(|| panic!("missing entry {name}"))
        .id
        .get()
        .to_string()
}
fn move_options(
    archive: &Archive,
    selected: &[&str],
    target: &str,
    conflict: ConflictPolicy,
) -> MoveOptions {
    MoveOptions {
        selected: selected.iter().map(|name| row_id(archive, name)).collect(),
        directory: row_id(archive, "资料/"),
        target: if target.is_empty() {
            String::new()
        } else {
            row_id(archive, target)
        },
        conflict,
    }
}
#[test]
fn three_formats_move_mixed_files_folders_empty_directories_and_move_up() {
    for extension in ["zip", "tar", "tar.gz"] {
        let f = Fixture::new();
        fs::create_dir_all(f.0.join("inputs/资料/目标")).unwrap();
        fs::create_dir_all(f.0.join("inputs/资料/嵌套/子目录")).unwrap();
        fs::write(f.0.join("inputs/资料/嵌套/子目录/a.txt"), b"nested data").unwrap();
        let path = f.archive(extension);
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let options = move_options(
            &archive,
            &["资料/原文件.txt", "资料/空目录/", "资料/嵌套/"],
            "资料/目标/",
            ConflictPolicy::Ask,
        );
        let job = archive.move_job(options, &Cancellation::default()).unwrap();
        drop(archive);
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        assert_eq!(result.kind, TaskKind::Move);
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        for name in [
            "资料/目标/原文件.txt",
            "资料/目标/空目录/",
            "资料/目标/嵌套/子目录/a.txt",
        ] {
            assert!(
                archive.rows.iter().any(|r| r.raw_name == name.as_bytes()),
                "{name}"
            );
        }
        assert!(
            !archive
                .rows
                .iter()
                .any(|r| r.raw_name == "资料/原文件.txt".as_bytes()
                    || r.raw_name.starts_with("资料/嵌套/".as_bytes()))
        );
        if let Some(output) = std::env::var_os("XDZIP_MOVE_INTEROP_OUTPUT") {
            fs::create_dir_all(&output).unwrap();
            fs::copy(
                &path,
                PathBuf::from(output).join(format!("moved.{extension}")),
            )
            .unwrap();
        }
        let options = move_options(&archive, &["资料/目标/"], "", ConflictPolicy::Ask);
        let job = archive.move_job(options, &Cancellation::default()).unwrap();
        drop(archive);
        assert_eq!(
            execute(job, &Control::default(), |_| {}).status,
            Status::Succeeded
        );
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        assert!(
            archive
                .rows
                .iter()
                .any(|r| r.raw_name == "目标/原文件.txt".as_bytes())
        );
        assert!(
            !archive
                .rows
                .iter()
                .any(|r| r.raw_name.starts_with("资料/目标/".as_bytes()))
        );
    }
}
#[test]
fn moves_merge_directories_and_keep_skipped_sources() {
    for extension in ["zip", "tar", "tar.gz"] {
        for policy in [
            ConflictPolicy::Skip,
            ConflictPolicy::Rename,
            ConflictPolicy::Overwrite,
        ] {
            let f = Fixture::new();
            fs::create_dir_all(f.0.join("inputs/资料/源")).unwrap();
            fs::create_dir_all(f.0.join("inputs/资料/目标/源")).unwrap();
            fs::write(f.0.join("inputs/资料/源/a.txt"), b"incoming").unwrap();
            fs::write(f.0.join("inputs/资料/源/b.txt"), b"other").unwrap();
            fs::write(f.0.join("inputs/资料/目标/源/a.txt"), b"existing").unwrap();
            let path = f.archive(extension);
            let archive = Archive::open(&path, &Cancellation::default()).unwrap();
            let job = archive
                .move_job(
                    move_options(&archive, &["资料/源/"], "资料/目标/", policy),
                    &Cancellation::default(),
                )
                .unwrap();
            drop(archive);
            let result = execute(job, &Control::default(), |_| {});
            assert_eq!(result.status, Status::Succeeded, "{}", result.error);
            let archive = Archive::open(&path, &Cancellation::default()).unwrap();
            let has = |name: &str| archive.rows.iter().any(|r| r.raw_name == name.as_bytes());
            assert!(has("资料/目标/源/b.txt"));
            assert!(!has("资料/源/b.txt"));
            assert_eq!(has("资料/源/a.txt"), policy == ConflictPolicy::Skip);
            assert_eq!(has("资料/源/"), policy == ConflictPolicy::Skip);
            assert_eq!(
                has("资料/目标/源/a (2).txt"),
                policy == ConflictPolicy::Rename
            );
            assert_eq!(
                archive
                    .rows
                    .iter()
                    .filter(|r| r.raw_name == "资料/目标/源/".as_bytes())
                    .count(),
                1
            );
        }
    }
}
#[test]
fn move_rejects_selected_descendant_original_location_and_stale_ids() {
    let f = Fixture::new();
    let path = f.archive("zip");
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let mut options = MoveOptions {
        selected: vec![row_id(&archive, "资料/")],
        directory: String::new(),
        target: row_id(&archive, "资料/空目录/"),
        conflict: ConflictPolicy::Ask,
    };
    assert_eq!(
        archive
            .move_job(options.clone(), &Cancellation::default())
            .err(),
        Some("move_selected_directory")
    );
    options.target = row_id(&archive, "资料/");
    assert_eq!(
        archive
            .move_job(options.clone(), &Cancellation::default())
            .err(),
        Some("move_selected_directory")
    );
    options.target.clear();
    assert_eq!(
        archive.move_job(options, &Cancellation::default()).err(),
        Some("move_same_directory")
    );
    let mut options = move_options(
        &archive,
        &["资料/原文件.txt"],
        "资料/空目录/",
        ConflictPolicy::Ask,
    );
    options.selected = vec!["99999999".into()];
    assert_eq!(
        archive.move_job(options, &Cancellation::default()).err(),
        Some("invalid_selection")
    );
}
#[test]
fn move_cancel_before_commit_preserves_original_bytes() {
    let f = Fixture::new();
    let path = f.archive("zip");
    let before = fs::read(&path).unwrap();
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let job = archive
        .move_job(
            move_options(
                &archive,
                &["资料/原文件.txt"],
                "资料/空目录/",
                ConflictPolicy::Ask,
            ),
            &Cancellation::default(),
        )
        .unwrap();
    drop(archive);
    let control = Control::default();
    let result = execute(job, &control, |s| {
        if s.status == Status::Verifying {
            control.cancel();
        }
    });
    assert_eq!(result.status, Status::Cancelled);
    assert_eq!(fs::read(path).unwrap(), before);
}

struct EmptyFiles(Vec<EncodeEntry>);
impl EncodeInput for EmptyFiles {
    fn entries(&self) -> &[EncodeEntry] {
        &self.0
    }
    fn open(&self, _: usize) -> Result<Box<dyn Read + '_>, EncodeError> {
        Ok(Box::new(std::io::empty()))
    }
}

#[test]
fn move_at_namespace_limit_counts_final_names_without_stale_sources() {
    let f = Fixture::new();
    let path = f.0.join("limit.zip");
    let mut entries = vec![EncodeEntry {
        name: "target".into(),
        directory: true,
        size: 0,
        modified_unix: 0,
    }];
    entries.extend((0..99_999).map(|n| EncodeEntry {
        name: format!("f{n:05}"),
        directory: false,
        size: 0,
        modified_unix: 0,
    }));
    let mut bytes = Vec::new();
    xdzip_codec_zip::ZipCodec
        .encode(
            &EmptyFiles(entries),
            &mut bytes,
            EncodeSettings {
                solid: false,
                encrypt_headers: false,
                method: "store",
                level: 6,
                password: None,
            },
            &Cancellation::default(),
            &mut |_| {},
        )
        .unwrap();
    fs::write(&path, bytes).unwrap();
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let options = MoveOptions {
        selected: vec![row_id(&archive, "f00000")],
        directory: String::new(),
        target: row_id(&archive, "target/"),
        conflict: ConflictPolicy::Ask,
    };
    let job = archive.move_job(options, &Cancellation::default()).unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    assert_eq!(archive.rows.len(), 100_000);
    assert!(archive.rows.iter().any(|r| r.raw_name == b"target/f00000"));
}

#[test]
fn moving_last_child_keeps_an_implicit_source_directory_empty() {
    let f = Fixture::new();
    let path = f.0.join("implicit.zip");
    let entries = EmptyFiles(vec![
        EncodeEntry {
            name: "implicit/file.txt".into(),
            directory: false,
            size: 0,
            modified_unix: 0,
        },
        EncodeEntry {
            name: "target".into(),
            directory: true,
            size: 0,
            modified_unix: 0,
        },
    ]);
    let mut bytes = Vec::new();
    xdzip_codec_zip::ZipCodec
        .encode(
            &entries,
            &mut bytes,
            EncodeSettings {
                solid: false,
                encrypt_headers: false,
                method: "store",
                level: 6,
                password: None,
            },
            &Cancellation::default(),
            &mut |_| {},
        )
        .unwrap();
    fs::write(&path, bytes).unwrap();
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let directory = archive
        .directories
        .as_ref()
        .unwrap()
        .iter()
        .find(|d| d.path == "implicit/")
        .unwrap();
    let options = MoveOptions {
        selected: vec![row_id(&archive, "implicit/file.txt")],
        directory: format!("d{}", directory.id),
        target: row_id(&archive, "target/"),
        conflict: ConflictPolicy::Ask,
    };
    let job = archive.move_job(options, &Cancellation::default()).unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    assert!(
        archive
            .rows
            .iter()
            .any(|r| r.raw_name == b"implicit/" && r.directory)
    );
    assert!(
        archive
            .rows
            .iter()
            .any(|r| r.raw_name == b"target/file.txt")
    );
    assert!(
        !archive
            .rows
            .iter()
            .any(|r| r.raw_name == b"implicit/file.txt")
    );
}

#[test]
fn skipped_child_preserves_explicit_source_directory_when_destination_is_implicit() {
    use xdzip_codec_api::Format;
    for format in [Format::Zip, Format::Tar, Format::TarGzip] {
        let f = Fixture::new();
        let path = f.0.join("implicit-merge.archive");
        let entries = EmptyFiles(
            [
                ("source", true),
                ("source/a.txt", false),
                ("source/b.txt", false),
                ("target/source/a.txt", false),
            ]
            .into_iter()
            .map(|(name, directory)| EncodeEntry {
                name: name.into(),
                directory,
                size: 0,
                modified_unix: 1_700_000_000,
            })
            .collect(),
        );
        let mut bytes = Vec::new();
        codec(format)
            .encode(
                &entries,
                &mut bytes,
                EncodeSettings {
                    solid: false,
                    encrypt_headers: false,
                    method: if format == Format::Tar {
                        "store"
                    } else {
                        "deflate"
                    },
                    level: 6,
                    password: None,
                },
                &Cancellation::default(),
                &mut |_| {},
            )
            .unwrap();
        fs::write(&path, bytes).unwrap();
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let original = archive
            .rows
            .iter()
            .find(|r| r.raw_name == b"source/")
            .unwrap()
            .clone();
        let job = archive
            .move_job(
                MoveOptions {
                    selected: vec![row_id(&archive, "source/")],
                    directory: String::new(),
                    target: format!(
                        "d{}",
                        archive
                            .directories
                            .as_ref()
                            .unwrap()
                            .iter()
                            .find(|d| d.path == "target/")
                            .unwrap()
                            .id
                    ),
                    conflict: ConflictPolicy::Skip,
                },
                &Cancellation::default(),
            )
            .unwrap();
        drop(archive);
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let retained = archive
            .rows
            .iter()
            .find(|r| r.raw_name == b"source/")
            .unwrap();
        assert_eq!(retained.modified_dos, original.modified_dos);
        assert!(archive.rows.iter().any(|r| r.raw_name == b"source/a.txt"));
        assert!(
            archive
                .rows
                .iter()
                .any(|r| r.raw_name == b"target/source/b.txt")
        );
        assert!(!archive.rows.iter().any(|r| r.raw_name == b"source/b.txt"));
    }
}

#[test]
fn three_formats_filter_added_metadata_and_preserve_existing_metadata() {
    for (extension, format) in [
        ("zip", Format::Zip),
        ("tar", Format::Tar),
        ("tar.gz", Format::TarGzip),
    ] {
        let f = Fixture::new();
        let path = f.0.join(format!("archive.{extension}"));
        // Existing records are deliberately encoded without the host's new-input filter.
        let originals = EmptyFiles(
            ["原文件.txt", ".DS_Store", "__MACOSX/._original"]
                .iter()
                .map(|name| EncodeEntry {
                    name: (*name).into(),
                    directory: false,
                    size: 0,
                    modified_unix: 0,
                })
                .collect(),
        );
        let mut bytes = Vec::new();
        codec(format)
            .encode(
                &originals,
                &mut bytes,
                EncodeSettings {
                    solid: false,
                    encrypt_headers: false,
                    method: if extension == "tar" {
                        "store"
                    } else {
                        "deflate"
                    },
                    level: 6,
                    password: None,
                },
                &Cancellation::default(),
                &mut |_| {},
            )
            .unwrap();
        fs::write(&path, bytes).unwrap();
        for directory in [
            "add/空目录",
            "add/__MACOSX",
            "add/仅元数据/子目录",
            "_MACOSX",
        ] {
            fs::create_dir_all(f.0.join(directory)).unwrap();
        }
        for name in [
            ".DS_Store",
            "_MACOSX/._root",
            "add/.DS_Store",
            "add/__MACOSX/._new",
            "add/仅元数据/子目录/.DS_Store",
        ] {
            fs::write(f.0.join(name), b"new metadata").unwrap();
        }
        let archive = Archive::open(&path, &Cancellation::default()).unwrap();
        let job = archive
            .update_job(
                Options {
                    inputs: ["add", ".DS_Store", "_MACOSX"]
                        .iter()
                        .map(|p| f.0.join(p).to_string_lossy().into_owned())
                        .collect(),
                    directory: String::new(),
                    conflict: ConflictPolicy::Ask,
                },
                &Cancellation::default(),
            )
            .unwrap();
        drop(archive);
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        let updated = Archive::open(&path, &Cancellation::default()).unwrap();
        let names: Vec<_> = updated
            .rows
            .iter()
            .map(|r| r.display_name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "原文件.txt",
                ".DS_Store",
                "__MACOSX/._original",
                "add/",
                "add/新文件.txt",
                "add/空目录/"
            ]
        );
        assert_eq!(
            fs::read(f.0.join("add/__MACOSX/._new")).unwrap(),
            b"new metadata"
        );
        if let Some(output) = std::env::var_os("XDZIP_METADATA_INTEROP_OUTPUT") {
            fs::create_dir_all(&output).unwrap();
            fs::copy(
                &path,
                PathBuf::from(output).join(format!("updated.{extension}")),
            )
            .unwrap();
        }
    }
}
#[test]
fn metadata_only_addition_fails_without_rewriting_any_archive() {
    for extension in ["zip", "tar", "tar.gz"] {
        let f = Fixture::new();
        let path = f.archive(extension);
        let original = fs::read(&path).unwrap();
        fs::create_dir_all(f.0.join("仅元数据/子目录/_MACOSX")).unwrap();
        fs::create_dir(f.0.join("__MACOSX")).unwrap();
        fs::write(f.0.join(".DS_Store"), b"metadata").unwrap();
        fs::write(f.0.join("__MACOSX/._root"), b"metadata").unwrap();
        fs::write(f.0.join("仅元数据/子目录/_MACOSX/._file"), b"metadata").unwrap();
        for inputs in [
            vec![".DS_Store"],
            vec!["__MACOSX"],
            vec!["仅元数据"],
            vec![".DS_Store", "__MACOSX", "仅元数据"],
        ] {
            let archive = Archive::open(&path, &Cancellation::default()).unwrap();
            let job = archive
                .update_job(
                    Options {
                        inputs: inputs
                            .iter()
                            .map(|p| f.0.join(p).to_string_lossy().into_owned())
                            .collect(),
                        directory: "1".into(),
                        conflict: ConflictPolicy::Overwrite,
                    },
                    &Cancellation::default(),
                )
                .unwrap();
            drop(archive);
            let result = execute(job, &Control::default(), |s| {
                assert!(!matches!(
                    s.status,
                    Status::Running | Status::Verifying | Status::Waiting
                ));
            });
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.error, "empty_input");
            assert_eq!(result.written_bytes, 0);
            assert_eq!(fs::read(&path).unwrap(), original);
            assert!(!result.cleanup_warning);
        }
    }
}

fn edit_options(
    archive: &Archive,
    directory: &str,
    names: &[&str],
    action: EntryEdit,
) -> EntryEditOptions {
    EntryEditOptions {
        selected: names.iter().map(|name| row_id(archive, name)).collect(),
        directory: if directory.is_empty() {
            String::new()
        } else {
            row_id(archive, directory)
        },
        action,
    }
}

fn apply_entry_edit(
    path: &std::path::Path,
    options: EntryEditOptions,
    archive: Archive,
) -> Archive {
    let cancel = Cancellation::default();
    let job = archive.edit_entries_job(options, &cancel).unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    Archive::open(path, &cancel).unwrap()
}

fn exercise_entry_edits(extension: &str) {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.0.join("inputs/资料/rename me/child")).unwrap();
    fs::write(
        fixture.0.join("inputs/资料/rename me/child/data.bin"),
        b"a nested record",
    )
    .unwrap();
    let path = fixture.archive(extension);
    let path = if extension == "tar.gz" {
        let renamed = path.with_file_name("alias.gz");
        fs::rename(path, &renamed).unwrap();
        renamed
    } else {
        path
    };
    let archive = Archive::open(&path, &Cancellation::default()).unwrap();
    let format = archive.format;
    let options = edit_options(
        &archive,
        "资料/",
        &["资料/原文件.txt"],
        EntryEdit::Rename("new.txt".into()),
    );
    let archive = apply_entry_edit(&path, options, archive);
    let options = edit_options(
        &archive,
        "资料/",
        &["资料/rename me/"],
        EntryEdit::Rename("Rename Me".into()),
    );
    let archive = apply_entry_edit(&path, options, archive);
    assert_eq!(
        crate::native_backend_tests::known_contents(&archive),
        BTreeMap::from([
            (
                "资料/Rename Me/child/data.bin".to_owned(),
                b"a nested record".to_vec()
            ),
            ("资料/new.txt".to_owned(), b"original bytes".to_vec()),
        ])
    );
    let options = edit_options(
        &archive,
        "资料/",
        &["资料/new.txt", "资料/Rename Me/"],
        EntryEdit::Delete,
    );
    let archive = apply_entry_edit(&path, options, archive);
    assert!(archive.rows.iter().all(|row| row.directory));
    assert!(
        archive
            .rows
            .iter()
            .any(|row| row.name_bytes() == "资料/空目录/".as_bytes())
    );
    let options = edit_options(&archive, "", &["资料/"], EntryEdit::Delete);
    let archive = apply_entry_edit(&path, options, archive);
    assert_eq!(archive.format, format);
    assert!(archive.rows.is_empty());
}

#[test]
fn zip_and_tar_rename_and_delete_preserve_content_and_empty_archives() {
    for format in ["zip", "tar", "tar.gz"] {
        exercise_entry_edits(format);
    }
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn seven_zip_rename_and_delete_preserve_content_and_empty_archive() {
    exercise_entry_edits("7z");
}

#[test]
fn entry_edits_reject_wrong_selection_invalid_names_and_conflicts() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("inputs/资料/existing.txt"), b"sibling").unwrap();
    let path = fixture.archive("zip");
    let original = fs::read(&path).unwrap();
    let cancel = Cancellation::default();
    let archive = Archive::open(&path, &cancel).unwrap();
    for (name, code) in [
        ("..", "entry_name_invalid"),
        ("blocked/here", "entry_name_invalid"),
        ("CON.txt", "entry_name_invalid"),
        ("原文件.txt", "entry_name_unchanged"),
    ] {
        let options = edit_options(
            &archive,
            "资料/",
            &["资料/原文件.txt"],
            EntryEdit::Rename(name.into()),
        );
        assert_eq!(archive.edit_entries_job(options, &cancel).err(), Some(code));
    }
    let options = edit_options(&archive, "", &["资料/原文件.txt"], EntryEdit::Delete);
    assert_eq!(
        archive.edit_entries_job(options, &cancel).err(),
        Some("invalid_selection")
    );
    let mut options = edit_options(
        &archive,
        "资料/",
        &["资料/原文件.txt", "资料/空目录/"],
        EntryEdit::Delete,
    );
    options.selected.push("99999".into());
    assert_eq!(
        archive.edit_entries_job(options, &cancel).err(),
        Some("invalid_selection")
    );
    for name in ["existing.txt", "空目录"] {
        let options = edit_options(
            &archive,
            "资料/",
            &["资料/原文件.txt"],
            EntryEdit::Rename(name.into()),
        );
        let result = execute(
            archive.edit_entries_job(options, &cancel).unwrap(),
            &Control::default(),
            |_| {},
        );
        assert_eq!(
            (result.kind, result.status, result.error.as_str()),
            (TaskKind::Rename, Status::Failed, "entry_name_exists")
        );
    }
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn deleting_last_child_keeps_an_implicit_source_folder_and_rejects_cancelled_or_changed_sources() {
    let fixture = Fixture::new();
    let path = fixture.0.join("implicit.zip");
    let entries = EmptyFiles(vec![
        EncodeEntry {
            name: "implicit/last.txt".into(),
            directory: false,
            size: 0,
            modified_unix: 0,
        },
        EncodeEntry {
            name: "existing/other.txt".into(),
            directory: false,
            size: 0,
            modified_unix: 0,
        },
    ]);
    let mut bytes = Vec::new();
    let cancel = Cancellation::default();
    codec(Format::Zip)
        .encode(
            &entries,
            &mut bytes,
            EncodeSettings {
                solid: false,
                encrypt_headers: false,
                method: "store",
                level: 6,
                password: None,
            },
            &cancel,
            &mut |_| {},
        )
        .unwrap();
    fs::write(&path, &bytes).unwrap();
    let archive = Archive::open(&path, &cancel).unwrap();
    let id = |name| {
        format!(
            "d{}",
            archive
                .directories
                .as_ref()
                .unwrap()
                .iter()
                .find(|dir| dir.path == name)
                .unwrap()
                .id
        )
    };
    let duplicate = fixture.0.join("add/existing");
    fs::create_dir(&duplicate).unwrap();
    let job = archive
        .update_job(
            Options {
                inputs: vec![duplicate.to_string_lossy().into_owned()],
                directory: String::new(),
                conflict: ConflictPolicy::Ask,
            },
            &cancel,
        )
        .unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.error, "name_collision");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let implicit = id("implicit/");
    let options = EntryEditOptions {
        selected: vec![implicit.clone()],
        directory: String::new(),
        action: EntryEdit::Rename("existing".into()),
    };
    assert_eq!(
        execute(
            archive.edit_entries_job(options, &cancel).unwrap(),
            &Control::default(),
            |_| {}
        )
        .error,
        "entry_name_exists"
    );
    let options = EntryEditOptions {
        selected: vec![implicit.clone()],
        directory: String::new(),
        action: EntryEdit::Rename("renamed".into()),
    };
    let archive = apply_entry_edit(&path, options, archive);
    let prefix = format!(
        "d{}",
        archive
            .directories
            .as_ref()
            .unwrap()
            .iter()
            .find(|dir| dir.path == "renamed/")
            .unwrap()
            .id
    );
    assert!(
        archive
            .rows
            .iter()
            .any(|row| row.name_bytes() == b"renamed/last.txt")
    );
    let options = EntryEditOptions {
        selected: vec![row_id(&archive, "renamed/last.txt")],
        directory: prefix,
        action: EntryEdit::Delete,
    };
    let original = fs::read(&path).unwrap();
    let control = Control::default();
    let result = execute(
        archive.edit_entries_job(options.clone(), &cancel).unwrap(),
        &control,
        |snapshot| {
            if snapshot.status == Status::Verifying {
                control.cancel();
            }
        },
    );
    assert_eq!(result.status, Status::Cancelled);
    assert_eq!(fs::read(&path).unwrap(), original);
    let archive = apply_entry_edit(&path, options, archive);
    assert!(
        archive
            .rows
            .iter()
            .any(|row| row.name_bytes() == b"renamed/" && row.directory)
    );
    assert!(
        !archive
            .rows
            .iter()
            .any(|row| row.name_bytes() == b"renamed/last.txt")
    );
    let options = edit_options(&archive, "", &["renamed/"], EntryEdit::Delete);
    let job = archive.edit_entries_job(options, &cancel).unwrap();
    let mut changed = fs::read(&path).unwrap();
    changed.push(0);
    fs::write(&path, &changed).unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(
        (result.kind, result.status, result.error.as_str()),
        (TaskKind::Delete, Status::Failed, "source_changed")
    );
    assert_eq!(fs::read(&path).unwrap(), changed);
}

fn extended_archive(
    fixture: &Fixture,
    suffix: &str,
    filter: xdzip_codec_stream::controlled::Filter,
) -> PathBuf {
    use std::io::Write;
    use xdzip_codec_stream::{FrameWriter, controlled::Filter};
    let host = fixture.0.join("project");
    fs::create_dir_all(host.join("target")).unwrap();
    fs::create_dir_all(host.join("empty")).unwrap();
    fs::write(host.join("source.bin"), extended_payload()).unwrap();
    fs::write(fixture.0.join("add/extra.txt"), b"extra bytes").unwrap();
    let name = if filter == Filter::Identity {
        suffix
    } else {
        "unfiltered.tar"
    };
    let mut result = None;
    creation::run(
        creation::Job {
            target_identity: None,
            input_selection: None,
            options: creation::Options {
                exclusions: Default::default(),
                inputs: vec![host.to_string_lossy().into_owned()],
                target: fixture.0.to_string_lossy().into_owned(),
                name: name.into(),
                method: if name.ends_with(".iso") {
                    260
                } else if filter == Filter::Identity {
                    259
                } else {
                    0
                },
                level: if name.ends_with(".iso") { 0 } else { 6 },
                conflict: ConflictPolicy::Ask,
                sha256_manifest: false,
                volume_bytes: 0,
                solid: false,
                encrypt_headers: false,
                password: None,
            },
        },
        1,
        &Control::default(),
        &mut |snapshot| result = Some(snapshot),
    );
    let result = result.unwrap();
    assert_eq!(result.status, Status::Succeeded, "{name}: {}", result.error);
    if filter == Filter::Identity {
        return fixture.0.join(name);
    }
    let path = fixture.0.join(suffix);
    let mut writer = FrameWriter::new(fs::File::create(&path).unwrap(), filter, 6).unwrap();
    writer
        .write_all(&fs::read(fixture.0.join(name)).unwrap())
        .unwrap();
    writer.finish().unwrap();
    path
}

fn extended_payload() -> Vec<u8> {
    // Large enough to exercise multiple outer blocks, dictionary resets and
    // range state across calls, with long runs and high-entropy sections.
    let mut x = 1729u32;
    (0..180_003)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            if i % 4096 < 800 { 0x61 } else { x as u8 }
        })
        .collect()
}

#[test]
fn extended_formats_rename_move_add_and_delete_transactionally() {
    use xdzip_codec_stream::controlled::Filter;
    let cancel = Cancellation::default();
    for (name, format, filter) in [
        ("edit.txz", Format::TarXz, Filter::Xz),
        ("edit.tar.xz", Format::TarXz, Filter::Xz),
        ("edit.tzst", Format::TarZstd, Filter::Zstd),
        ("edit.tar.zst", Format::TarZstd, Filter::Zstd),
        ("edit.tar.lz4", Format::TarLz4, Filter::Lz4),
        ("edit.tar.bz2", Format::TarBzip2, Filter::Bzip2),
        ("edit.tar.lzma", Format::TarLzma, Filter::Lzma),
        ("edit.tar.lz", Format::TarLzip, Filter::Lzip),
        ("edit.tar.Z", Format::TarCompress, Filter::Compress),
        ("edit.tar.br", Format::TarBrotli, Filter::Brotli),
        ("edit.lzh", Format::Lha, Filter::Identity),
        ("edit.lha", Format::Lha, Filter::Identity),
        ("edit.iso", Format::Iso, Filter::Identity),
    ] {
        let fixture = Fixture::new();
        let path = extended_archive(&fixture, name, filter);
        let archive = Archive::open(&path, &cancel).unwrap();
        assert_eq!(archive.format, format, "{name}");
        assert!(archive.can_update(), "{name}");
        let options = edit_options(
            &archive,
            "project/",
            &["project/source.bin"],
            EntryEdit::Rename("renamed.bin".into()),
        );
        let archive = apply_entry_edit(&path, options, archive);

        let options = MoveOptions {
            selected: vec![row_id(&archive, "project/renamed.bin")],
            directory: row_id(&archive, "project/"),
            target: row_id(&archive, "project/target/"),
            conflict: ConflictPolicy::Ask,
        };
        let job = archive.move_job(options, &cancel).unwrap();
        drop(archive);
        let result = execute(job, &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{name}: {}", result.error);

        let extra = fixture.0.join("add/extra.txt");
        let added_content = b"extra bytes";
        for incoming in [added_content.as_slice(), b"refused duplicate".as_slice()] {
            let original = fs::read(&path).unwrap();
            fs::write(&extra, incoming).unwrap();
            let archive = Archive::open(&path, &cancel).unwrap();
            let job = archive
                .update_job(
                    Options {
                        inputs: vec![extra.to_string_lossy().into_owned()],
                        directory: row_id(&archive, "project/target/"),
                        conflict: ConflictPolicy::Overwrite,
                    },
                    &cancel,
                )
                .unwrap();
            drop(archive);
            let result = execute(job, &Control::default(), |_| {});
            if incoming == added_content {
                assert_eq!(result.status, Status::Succeeded, "{name}: {}", result.error);
            } else {
                assert_eq!(result.error, "name_collision", "{name}");
                assert_eq!(fs::read(&path).unwrap(), original);
            }
            let archive = Archive::open(&path, &cancel).unwrap();
            let contents = crate::native_backend_tests::known_contents(&archive);
            assert_eq!(contents["project/target/extra.txt"], added_content);
            assert_eq!(contents["project/target/renamed.bin"], extended_payload());
            assert_eq!(contents.len(), 2);
        }
        if let Some(out) = std::env::var_os("XDZIP_EXTENDED_EDIT_OUTPUT") {
            let out = PathBuf::from(out);
            fs::create_dir_all(&out).unwrap();
            fs::copy(&path, out.join(name)).unwrap();
            fs::write(out.join("expected.bin"), extended_payload()).unwrap();
        }

        let archive = Archive::open(&path, &cancel).unwrap();
        let options = edit_options(
            &archive,
            "project/",
            &["project/target/", "project/empty/"],
            EntryEdit::Delete,
        );
        let original = fs::read(&path).unwrap();
        let stop = Control::default();
        let job = archive.edit_entries_job(options.clone(), &cancel).unwrap();
        let result = execute(job, &stop, |snapshot| {
            if snapshot.status == Status::Verifying {
                stop.cancel();
            }
        });
        assert_eq!(result.status, Status::Cancelled, "{name}");
        assert_eq!(fs::read(&path).unwrap(), original);
        let archive = apply_entry_edit(&path, options, archive);
        assert_eq!(archive.rows.len(), 1, "{name}");
        let options = edit_options(&archive, "", &["project/"], EntryEdit::Delete);
        let archive = apply_entry_edit(&path, options, archive);
        assert_eq!(archive.format, format, "{name}");
        assert!(archive.rows.is_empty(), "{name}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn native_edit_names_round_trip_through_add_rename_and_extraction() {
    use std::collections::BTreeSet;

    let cancel = Cancellation::default();
    for extension in ["zip", "tar.gz", "7z", "lzh"] {
        let f = Fixture::new();
        let path = f.archive(extension);
        let mut expected_files =
            BTreeMap::from([("资料/原文件.txt".into(), b"original bytes".to_vec())]);
        let mut expected_dirs = BTreeSet::from(["资料".to_owned(), "资料/空目录".to_owned()]);
        let mut inputs = Vec::new();
        for (group, entries) in [
            (
                "left",
                [
                    ("Case.txt", b"upper file".as_slice()),
                    ("café.txt", b"composed file"),
                    ("Docs/upper.txt", b"upper directory"),
                    ("Résumé/a.txt", b"composed directory"),
                    ("rating*.txt", b"literal star"),
                ],
            ),
            (
                "right",
                [
                    ("case.txt", b"lower file".as_slice()),
                    ("cafe\u{301}.txt", b"decomposed file"),
                    ("docs/lower.txt", b"lower directory"),
                    ("Re\u{301}sume\u{301}/b.txt", b"decomposed directory"),
                    ("rating?.txt", b"literal question mark"),
                ],
            ),
        ] {
            let source = f.0.join(group);
            fs::create_dir(&source).unwrap();
            for (name, bytes) in entries {
                if let Some((parent, _)) = name.rsplit_once('/') {
                    fs::create_dir_all(source.join(parent)).unwrap();
                    expected_dirs.insert(parent.into());
                }
                fs::write(source.join(name), bytes).unwrap();
                expected_files.insert(name.to_owned(), bytes.to_vec());
            }
            inputs.extend(fs::read_dir(source).unwrap().map(|entry| {
                entry
                    .unwrap()
                    .path()
                    .into_os_string()
                    .into_string()
                    .unwrap()
            }));
        }
        let archive = Archive::open(&path, &cancel).unwrap();
        let add = archive
            .update_job(
                Options {
                    inputs,
                    directory: String::new(),
                    conflict: ConflictPolicy::Ask,
                },
                &cancel,
            )
            .unwrap();
        drop(archive);
        let result = execute(add, &Control::default(), |_| {});
        assert_eq!(
            result.status,
            Status::Succeeded,
            "{extension}: {}",
            result.error
        );
        let mut archive = Archive::open(&path, &cancel).unwrap();
        assert_eq!(
            crate::native_backend_tests::known_contents(&archive),
            expected_files,
            "{extension}"
        );

        for (directory, selected, name) in [
            ("", "Case.txt", "CASE.txt"),
            ("", "Docs/", "DOCS"),
            ("资料/", "资料/原文件.txt", "label<\"|>*?.txt"),
        ] {
            let options = edit_options(
                &archive,
                directory,
                &[selected],
                EntryEdit::Rename(name.into()),
            );
            archive = apply_entry_edit(&path, options, archive);
        }
        for (original, renamed) in [
            ("Case.txt", "CASE.txt"),
            ("Docs/upper.txt", "DOCS/upper.txt"),
            ("资料/原文件.txt", "资料/label<\"|>*?.txt"),
        ] {
            let bytes = expected_files.remove(original).unwrap();
            expected_files.insert(renamed.into(), bytes);
        }
        assert!(expected_dirs.remove("Docs"));
        expected_dirs.insert("DOCS".into());
        let expected_names: BTreeSet<_> = expected_files
            .keys()
            .cloned()
            .chain(expected_dirs.iter().map(|name| format!("{name}/")))
            .collect();
        assert_eq!(archive.rows.len(), expected_names.len());
        assert_eq!(
            archive
                .rows
                .iter()
                .map(|row| std::str::from_utf8(row.name_bytes()).unwrap().to_owned())
                .collect::<BTreeSet<_>>(),
            expected_names,
            "{extension}"
        );
        assert_eq!(
            crate::native_backend_tests::known_contents(&archive),
            expected_files,
            "{extension}"
        );

        let before = fs::read(&path).unwrap();
        let duplicate = edit_options(
            &archive,
            "",
            &["CASE.txt"],
            EntryEdit::Rename("case.txt".into()),
        );
        let result = execute(
            archive.edit_entries_job(duplicate, &cancel).unwrap(),
            &Control::default(),
            |_| {},
        );
        assert_eq!(result.error, "entry_name_exists");
        assert_eq!(fs::read(&path).unwrap(), before);

        let destination = f.0.join("output");
        fs::create_dir_all(destination.join("DOCS")).unwrap();
        fs::write(destination.join("DOCS/existing.txt"), b"existing directory").unwrap();
        fs::write(destination.join("CASE.txt"), b"existing file").unwrap();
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
            3,
            &Control::default(),
            &mut |snapshot| final_state = Some(snapshot),
        );
        let completed = final_state.unwrap();
        assert_eq!(
            completed.status,
            Status::Succeeded,
            "{extension}: {}",
            completed.error
        );
        assert_eq!(completed.committed_files, expected_files.len() as u64);
        assert_eq!(completed.skipped_files, 0);
        assert_eq!(completed.omitted_details, 0);
        let mut renamed: Vec<_> = completed
            .details
            .iter()
            .filter_map(|item| Some((item.original_name.as_deref()?, item.name.as_str())))
            .collect();
        renamed.sort_unstable();
        assert_eq!(
            renamed,
            [
                ("CASE.txt", "CASE (1).txt"),
                ("DOCS", "DOCS (1)"),
                ("DOCS/upper.txt", "DOCS (1)/upper.txt"),
            ]
        );
        let mut observed = BTreeSet::new();
        let mut pending = vec![destination.clone()];
        while let Some(directory) = pending.pop() {
            for item in fs::read_dir(directory).unwrap() {
                let item = item.unwrap();
                let path = item.path();
                let relative = path.strip_prefix(&destination).unwrap().to_str().unwrap();
                let name = if item.file_type().unwrap().is_dir() {
                    pending.push(path.clone());
                    format!("{relative}/")
                } else {
                    relative.to_owned()
                };
                observed.insert(name);
            }
        }
        expected_names.into_iter().for_each(|name| {
            let renamed = match name.as_str() {
                "CASE.txt" => "CASE (1).txt",
                "DOCS/" => "DOCS (1)/",
                "DOCS/upper.txt" => "DOCS (1)/upper.txt",
                _ => &name,
            };
            assert!(observed.remove(renamed), "{extension}: {renamed}");
            if let Some(payload) = expected_files.get(&name) {
                assert_eq!(
                    &fs::read(destination.join(renamed)).unwrap(),
                    payload,
                    "{renamed}"
                );
            }
        });
        assert_eq!(
            observed,
            BTreeSet::from([
                "CASE.txt".into(),
                "DOCS/".into(),
                "DOCS/existing.txt".into()
            ])
        );
        assert_eq!(
            fs::read(destination.join("CASE.txt")).unwrap(),
            b"existing file"
        );
        assert_eq!(
            fs::read(destination.join("DOCS/existing.txt")).unwrap(),
            b"existing directory"
        );
    }
}

#[test]
fn unrepresentable_zip_rename_preserves_legacy_comment_and_archive_bytes() {
    let f = Fixture::new();
    let path = f.0.join("legacy-comment.zip");
    let entries = EmptyFiles(vec![EncodeEntry {
        name: "old.txt".into(),
        directory: false,
        size: 0,
        modified_unix: 0,
    }]);
    let cancel = Cancellation::default();
    let mut original = Vec::new();
    codec(Format::Zip)
        .encode(
            &entries,
            &mut original,
            EncodeSettings {
                method: "store",
                level: 6,
                solid: false,
                encrypt_headers: false,
                password: None,
            },
            &cancel,
            &mut |_| {},
        )
        .unwrap();

    let central = original
        .windows(4)
        .position(|bytes| bytes == b"PK\x01\x02")
        .unwrap();
    let end = original.len() - 22;
    assert_eq!(&original[end..end + 4], b"PK\x05\x06");
    original[7] &= !8;
    original[central + 9] &= !8;
    original[central + 32..central + 34].copy_from_slice(&1u16.to_le_bytes());
    original[end + 12..end + 16].copy_from_slice(&((end - central + 1) as u32).to_le_bytes());
    original.insert(end, 0x82);
    fs::write(&path, &original).unwrap();
    let archive = Archive::open(&path, &cancel).unwrap();
    let options = edit_options(
        &archive,
        "",
        &["old.txt"],
        EntryEdit::Rename("new?.txt".into()),
    );
    let job = archive.edit_entries_job(options, &cancel).unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "entry_name_unrepresentable");
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn bare_stream_suffix_rejects_empty_tar_before_commit() {
    use xdzip_codec_stream::controlled::Filter;
    let fixture = Fixture::new();
    let path = extended_archive(&fixture, "bare.xz", Filter::Xz);
    let cancel = Cancellation::default();
    let original = fs::read(&path).unwrap();
    let archive = Archive::open(&path, &cancel).unwrap();
    assert_eq!(archive.format, Format::TarXz);
    let options = edit_options(&archive, "", &["project/"], EntryEdit::Delete);
    let result = execute(
        archive.edit_entries_job(options, &cancel).unwrap(),
        &Control::default(),
        |_| {},
    );
    assert_eq!(result.error, "empty_tar_suffix");
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn copies_preserve_selection_empty_folders_and_both_archive_identities() {
    copy_between_formats(&["zip", "tar", "tar.gz"]);
}
#[test]
#[ignore = "requires built isolated codec worker"]
fn copies_to_native_archives() {
    copy_between_formats(&["7z", "lzh"]);
}
fn copy_between_formats(formats: &[&str]) {
    let source_fixture = Fixture::new();
    let path = source_fixture.archive("zip");
    let before = fs::read(&path).unwrap();
    let cancel = Cancellation::default();
    let source = Archive::open(&path, &cancel).unwrap();
    let mut options = move_options(
        &source,
        &["资料/空目录/", "资料/原文件.txt"],
        "",
        ConflictPolicy::Ask,
    );
    assert!(matches!(
        source.copy_entries_job(&source, options.clone(), &cancel),
        Err("protected_source")
    ));
    for ext in formats {
        let f = Fixture::new();
        let dest = f.archive(ext);
        let target = Archive::open(&dest, &cancel).unwrap();
        let task = target
            .copy_entries_job(&source, options.clone(), &cancel)
            .unwrap();
        let done = execute(task, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded, "{ext}: {}", done.error);
        assert_eq!(done.kind, TaskKind::CopyEntries);
        let updated = Archive::open(&dest, &cancel).unwrap();
        for name in ["空目录/", "原文件.txt", "资料/原文件.txt", "资料/空目录/"] {
            row_id(&updated, name);
        }
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    options.selected = vec![row_id(&source, "资料/")];
    options.directory.clear();
    let f = Fixture::new();
    let dest = f.archive("tar");
    let target = Archive::open(&dest, &cancel).unwrap();
    options.target = row_id(&target, "资料/");
    let done = execute(
        target.copy_entries_job(&source, options, &cancel).unwrap(),
        &Control::default(),
        |_| {},
    );
    assert_eq!(done.status, Status::Succeeded);
    let updated = Archive::open(&dest, &cancel).unwrap();
    row_id(&updated, "资料/资料/空目录/");
    row_id(&updated, "资料/资料/原文件.txt");
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn copy_password_conflict_cancel_and_stale_source_preserve_the_originals() {
    let f = Fixture::new();
    let source_path = f.0.join("protected.zip");
    let bytes = extraction::password_tests::archive_bytes(
        &[("原文件.txt", b"copied payload", Some("test-secret"), false)],
        8,
    );
    fs::write(&source_path, &bytes).unwrap();
    let cancel = Cancellation::default();
    let source = Archive::open(&source_path, &cancel).unwrap();
    let dest = f.archive("zip");
    for mode in [
        "cancel",
        "password",
        "skip",
        "rename",
        "overwrite",
        "changed",
    ] {
        let target = Archive::open(&dest, &cancel).unwrap();
        let before = fs::read(&dest).unwrap();
        let options = MoveOptions {
            directory: String::new(),
            target: row_id(&target, "资料/"),
            selected: vec![row_id(&source, "原文件.txt")],
            conflict: ConflictPolicy::Ask,
        };
        let job = target.copy_entries_job(&source, options, &cancel).unwrap();
        let control = Control::default();
        let mut asked = false;
        let mut conflict = false;
        let result = execute(job, &control, |s| {
            if let Some(prompt) = &s.password_prompt
                && !asked
            {
                asked = true;
                if mode == "password" {
                    assert!(control.cancel());
                } else {
                    assert!(control.respond_password(
                        prompt.id,
                        extraction::Password::new("test-secret".into()).unwrap()
                    ));
                }
            }
            if let Some(prompt) = &s.prompt
                && !conflict
            {
                conflict = true;
                assert!(prompt.overwrite_allowed);
                let answer = match mode {
                    "skip" => ConflictPolicy::Skip,
                    "rename" => ConflictPolicy::Rename,
                    _ => ConflictPolicy::Overwrite,
                };
                assert!(control.decide(prompt.id, answer, false));
            }
            if s.status == Status::Verifying {
                if mode == "cancel" {
                    control.cancel();
                }
                if mode == "changed" {
                    fs::write(&source_path, b"changed source").unwrap();
                }
            }
        });
        assert!(asked);
        assert_eq!(conflict, mode != "password");
        assert!(!result.cleanup_warning);
        if mode != "changed" {
            assert_eq!(fs::read(&source_path).unwrap(), bytes);
        }
        match mode {
            "rename" | "overwrite" => {
                assert_eq!(result.status, Status::Succeeded, "{}", result.error);
                let out = Archive::open(&dest, &cancel).unwrap();
                let id = row_id(
                    &out,
                    if mode == "rename" {
                        "资料/原文件 (2).txt"
                    } else {
                        "资料/原文件.txt"
                    },
                );
                assert_eq!(out.rows[id.parse::<usize>().unwrap() - 1].size, 14);
            }
            _ => {
                assert_eq!(fs::read(&dest).unwrap(), before);
                if mode == "skip" {
                    assert_eq!(result.skipped_files, 1);
                } else if mode == "changed" {
                    assert_eq!(result.error, "copy_source_changed");
                } else {
                    assert_eq!(result.status, Status::Cancelled);
                }
            }
        }
    }
}

#[test]
fn protected_zip_authenticates_even_discarded_files_and_never_downgrades() {
    let fixture = Fixture::new();
    let path = fixture.0.join("protected.zip");
    for (mode, second) in [
        ("mixed", None),
        ("different", Some("other")),
        ("wrong", Some("same")),
        ("prompt", Some("same")),
        ("verify", Some("same")),
        ("empty", Some("same")),
        ("delete", Some("same")),
    ] {
        let original = extraction::password_tests::archive_bytes(
            &[
                ("one", b"retained", Some("same"), false),
                ("two", b"deleted", second, false),
            ],
            8,
        );
        fs::write(&path, &original).unwrap();
        let control = Control::default();
        let archive = Archive::open(&path, &control.cancel).unwrap();
        let selected: &[&str] = if mode == "empty" {
            &["one", "two"]
        } else {
            &["two"]
        };
        let options = edit_options(&archive, "", selected, EntryEdit::Delete);
        if mode == "mixed" {
            assert!(!archive.can_update());
            assert!(archive.edit_entries_job(options, &control.cancel).is_err());
            assert_eq!(fs::read(&path).unwrap(), original);
            continue;
        }
        assert!(archive.can_update());
        let job = archive.edit_entries_job(options, &control.cancel).unwrap();
        drop(archive);
        let mut asked = false;
        let result = execute(job, &control, |s| {
            if let Some(prompt) = &s.password_prompt {
                assert!(!asked);
                asked = true;
                if mode == "prompt" {
                    control.cancel();
                } else {
                    let secret = if mode == "wrong" { "wrong" } else { "same" };
                    assert!(control.respond_password(
                        prompt.id,
                        extraction::Password::new(secret.into()).unwrap()
                    ));
                }
            }
            if mode == "verify" && s.status == Status::Verifying {
                control.cancel();
            }
        });
        assert!(asked && result.password_prompt.is_none());
        if mode == "delete" {
            assert_eq!(result.status, Status::Succeeded, "{}", result.error);
            let updated = Archive::open(&path, &Cancellation::default()).unwrap();
            assert_eq!(updated.rows.len(), 1);
            assert_eq!(updated.rows[0].name_bytes(), b"one");
            assert!(updated.can_update() && updated.rows[0].encrypted);
        } else {
            assert_eq!(
                result.status,
                if matches!(mode, "prompt" | "verify") {
                    Status::Cancelled
                } else {
                    Status::Failed
                },
                "{mode}: {}",
                result.error
            );
            if matches!(mode, "different" | "wrong") {
                assert!(
                    matches!(
                        result.error.as_str(),
                        "wrong_password" | "password_or_integrity"
                    ),
                    "{}",
                    result.error
                );
            }
            assert_eq!(fs::read(&path).unwrap(), original, "{mode}");
        }
    }
}

#[test]
fn protected_zip_rebuild_requires_confirmation_and_verifies_before_commit() {
    let fixture = Fixture::new();
    let path = fixture.0.join("change.zip");
    fs::write(
        &path,
        extraction::password_tests::archive_bytes(
            &[
                ("one", b"unchanged", None, false),
                ("empty", b"", None, false),
            ],
            8,
        ),
    )
    .unwrap();
    let before = fs::read(&path).unwrap();
    let control = Control::default();
    let archive = Archive::open(&path, &control.cancel).unwrap();
    let job = archive
        .protection_job(
            Some(creation::Password::new("first".into()).unwrap()),
            false,
            false,
            &control.cancel,
        )
        .unwrap();
    drop(archive);
    let cancelled = execute(job, &control, |s| {
        if s.status == Status::Verifying {
            control.cancel();
        }
    });
    assert_eq!(cancelled.status, Status::Cancelled);
    assert_eq!(fs::read(&path).unwrap(), before);
    for (old, new, confirmed, success) in [
        ("", "first", false, true),
        ("wrong", "second", false, false),
        ("first", "second", false, true),
        ("first", "", true, false),
        ("second", "", true, true),
    ] {
        let original = fs::read(&path).unwrap();
        let control = Control::default();
        let archive = Archive::open_with_password(
            &path,
            &control.cancel,
            (!old.is_empty()).then(|| extraction::Password::new(old.into()).unwrap()),
        )
        .unwrap();
        assert!(
            archive
                .protection_job(None, false, false, &control.cancel)
                .is_err()
        );
        let job = archive
            .protection_job(
                (!new.is_empty()).then(|| creation::Password::new(new.into()).unwrap()),
                false,
                confirmed,
                &control.cancel,
            )
            .unwrap();
        drop(archive);
        let result = execute(job, &control, |s| assert!(s.password_prompt.is_none()));
        if success {
            assert_eq!(result.status, Status::Succeeded, "{}", result.error);
            assert_eq!(result.verified_files, 2);
            let after = Archive::open(&path, &control.cancel).unwrap();
            assert_eq!(after.rows[0].encrypted, !new.is_empty());
        } else {
            assert_eq!(result.status, Status::Failed);
            assert_eq!(fs::read(&path).unwrap(), original);
        }
    }
}

#[test]
fn protected_zip_rename_and_add_use_the_opening_password() {
    let fixture = Fixture::new();
    let path = fixture.0.join("protected.zip");
    fs::write(
        &path,
        extraction::password_tests::archive_bytes(
            &[("one", b"unchanged content", Some("secret"), false)],
            8,
        ),
    )
    .unwrap();
    let open = || {
        Archive::open_with_password(
            &path,
            &Cancellation::default(),
            Some(extraction::Password::new("secret".into()).unwrap()),
        )
        .unwrap()
    };
    let archive = open();
    let renamed = edit_options(
        &archive,
        "",
        &["one"],
        EntryEdit::Rename("renamed.txt".into()),
    );
    let job = archive
        .edit_entries_job(renamed, &Cancellation::default())
        .unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |s| {
        assert!(s.password_prompt.is_none())
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = open();
    assert_eq!(archive.rows[0].name_bytes(), b"renamed.txt");
    let job = fixture.job(&archive, "", ConflictPolicy::Ask);
    drop(archive);
    let result = execute(job, &Control::default(), |s| {
        assert!(s.password_prompt.is_none())
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = open();
    assert_eq!(archive.rows.len(), 2);
    assert!(
        archive
            .rows
            .iter()
            .all(|row| row.encrypted && row.details.encryption.as_deref() == Some("AES-256"))
    );
}

#[test]
fn protected_copy_separates_source_and_destination_passwords_then_saves_text() {
    let f = Fixture::new();
    let source_path = f.0.join("source.zip");
    let target_path = f.0.join("target.zip");
    let bytes = extraction::password_tests::archive_bytes(
        &[("new.txt", b"copied", Some("source"), false)],
        8,
    );
    fs::write(&source_path, &bytes).unwrap();
    fs::write(
        &target_path,
        extraction::password_tests::archive_bytes(
            &[("old.txt", b"retained", Some("destination"), false)],
            8,
        ),
    )
    .unwrap();
    let control = Control::default();
    let source = Archive::open(&source_path, &control.cancel).unwrap();
    let target = Archive::open(&target_path, &control.cancel).unwrap();
    let job = target
        .copy_entries_job(
            &source,
            MoveOptions {
                selected: vec![row_id(&source, "new.txt")],
                directory: String::new(),
                target: String::new(),
                conflict: ConflictPolicy::Ask,
            },
            &control.cancel,
        )
        .unwrap();
    drop(target);
    let mut prompts = Vec::new();
    let result = execute(job, &control, |s| {
        if let Some(prompt) = &s.password_prompt {
            let secret = if prompts.is_empty() {
                assert_eq!(prompt.name, "target.zip");
                "destination"
            } else {
                assert_eq!(prompt.name, "new.txt");
                assert_ne!(prompts[0], prompt.id);
                "source"
            };
            prompts.push(prompt.id);
            assert!(
                control
                    .respond_password(prompt.id, extraction::Password::new(secret.into()).unwrap())
            );
        }
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(prompts.len(), 2);
    assert_eq!(fs::read(&source_path).unwrap(), bytes);
    let cancel = Cancellation::default();
    let password = extraction::Password::new("destination".into()).unwrap();
    let open =
        || Archive::open_with_password(&target_path, &cancel, Some(password.clone())).unwrap();
    let archive = open();
    let entry = archive
        .rows
        .iter()
        .find(|row| row.name_bytes() == b"new.txt")
        .unwrap()
        .id
        .get();
    assert_eq!(
        archive
            .preview(entry, Some(&password), &cancel)
            .unwrap()
            .bytes
            .as_slice(),
        b"copied"
    );
    let draft = f.0.join("draft");
    fs::write(&draft, b"edited").unwrap();
    let job = archive
        .replace_text_job(entry, &draft, None, &cancel)
        .unwrap();
    drop(archive);
    let result = execute(job, &Control::default(), |s| {
        assert!(s.password_prompt.is_none())
    });
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let archive = open();
    assert!(archive.rows.iter().all(|row| row.encrypted));
    assert_eq!(
        archive
            .preview(result.replacement_entry, Some(&password), &cancel)
            .unwrap()
            .bytes
            .as_slice(),
        b"edited"
    );
}

#[test]
fn nested_edit_rebuilds_three_levels_once_and_rejects_substituted_children() {
    let control = Cancellation::default();
    let nested = Fixture::new();
    let path = nested.0.join("child.zip");
    fs::copy(nested.archive("zip"), &path).unwrap();
    let middle = Fixture::new();
    fs::copy(&path, middle.0.join("inputs/资料/child.zip")).unwrap();
    let middle_path = middle.archive("tar");
    let root = Fixture::new();
    fs::copy(&middle_path, root.0.join("inputs/资料/middle.tar")).unwrap();
    let outer = root.archive("zip");
    let before = fs::read(&outer).unwrap();
    let original = fs::read(&path).unwrap();
    let layer_job = |build: &dyn Fn(&Archive) -> Job| {
        let parent = Archive::open(&outer, &control).unwrap();
        let mut container = Archive::open(&middle_path, &control).unwrap();
        container.source.protect_parents(&parent.source);
        container.source.parent_entry = row_id(&parent, "资料/middle.tar").parse().unwrap();
        let mut child = Archive::open(&path, &control).unwrap();
        child.source.protect_parents(&container.source);
        child.source.parent_entry = row_id(&container, "资料/child.zip").parse().unwrap();
        build(&child).with_parents(&[Some(parent), Some(container)], &control)
    };
    let create_job = || {
        layer_job(&|child| {
            let options = edit_options(
                child,
                "资料/",
                &["资料/原文件.txt"],
                EntryEdit::Rename("changed.txt".into()),
            );
            child.edit_entries_job(options, &control).unwrap()
        })
    };
    // Fail after one real byte of staged output, including after the inner
    // archives have already been rebuilt and verified.
    let middle_before = fs::read(&middle_path).unwrap();
    for (index, layer) in [&path, &middle_path, &outer].into_iter().enumerate() {
        let mut preparing = 0;
        let mut committing = false;
        let result = execute(create_job().unwrap(), &Control::default(), |s| {
            if s.status == Status::Preparing {
                if preparing == index {
                    creation::TEST_WRITE_LIMIT.set(Some(1));
                }
                preparing += 1;
            }
            committing |= s.status == Status::Committing;
        });
        creation::TEST_WRITE_LIMIT.set(None);
        assert_eq!(preparing, index + 1);
        assert_eq!(result.status, Status::Failed);
        assert_eq!(result.error, "disk_full");
        assert_eq!(result.current, layer.file_name().unwrap().to_string_lossy());
        assert!(!committing && !result.cleanup_warning);
        assert_eq!(result.committed_bytes, 0);
        assert_eq!(fs::read(&outer).unwrap(), before);
        assert_eq!(fs::read(&middle_path).unwrap(), middle_before);
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    let stopped = Control::default();
    let result = execute(create_job().unwrap(), &stopped, |s| {
        if s.status == Status::Verifying {
            stopped.cancel();
        }
    });
    assert_eq!(result.status, Status::Cancelled);
    assert_eq!(fs::read(&outer).unwrap(), before);
    let job = create_job().unwrap();
    fs::write(&path, b"changed").unwrap();
    let result = execute(job, &Control::default(), |_| {});
    assert_eq!(result.status, Status::Failed);
    assert_eq!(fs::read(&outer).unwrap(), before);
    fs::write(&path, &original).unwrap();
    let result = execute(create_job().unwrap(), &Control::default(), |_| {});
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    assert_eq!(fs::read(&path).unwrap(), original);
    let reopen = |archive: &std::path::Path, entry: &str, out: &std::path::Path| {
        let parent = Archive::open(archive, &control).unwrap();
        let bytes = parent
            .comparison_bytes(
                row_id(&parent, entry).parse().unwrap(),
                &control,
                NESTED_LIMIT,
            )
            .unwrap();
        fs::write(out, &*bytes).unwrap();
    };
    reopen(&outer, "资料/middle.tar", &middle_path);
    reopen(&middle_path, "资料/child.zip", &path);
    let file = nested.0.join("read.txt");
    reopen(&path, "资料/changed.txt", &file);
    assert_eq!(fs::read(&file).unwrap(), b"original bytes");

    // Reload each layer after every commit. Never reuse a stale physical ID.
    let commit = |build: &dyn Fn(&Archive) -> Job| {
        let result = execute(layer_job(build).unwrap(), &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        reopen(&outer, "资料/middle.tar", &middle_path);
        reopen(&middle_path, "资料/child.zip", &path);
        reopen(&outer, "资料/原文件.txt", &file);
        assert_eq!(fs::read(&file).unwrap(), b"original bytes");
        reopen(&middle_path, "资料/原文件.txt", &file);
        assert_eq!(fs::read(&file).unwrap(), b"original bytes");
    };
    commit(&|child| nested.job(child, &row_id(child, "资料/"), ConflictPolicy::Ask));
    reopen(&path, "资料/新文件.txt", &file);
    assert_eq!(fs::read(&file).unwrap(), b"new bytes");
    commit(&|child| {
        child
            .replace_text_job(
                row_id(child, "资料/changed.txt").parse().unwrap(),
                &file,
                None,
                &control,
            )
            .unwrap()
    });
    reopen(&path, "资料/changed.txt", &file);
    assert_eq!(fs::read(&file).unwrap(), b"new bytes");
    commit(&|child| {
        child
            .edit_entries_job(
                edit_options(child, "资料/", &["资料/新文件.txt"], EntryEdit::Delete),
                &control,
            )
            .unwrap()
    });
    let inner = Archive::open(&path, &control).unwrap();
    assert!(
        inner
            .rows
            .iter()
            .all(|row| row.display_name != "资料/新文件.txt")
    );
    reopen(&path, "资料/changed.txt", &file);
    assert_eq!(fs::read(&file).unwrap(), b"new bytes");
}

#[test]
fn create_batch_swap_and_delete_only_explicit_search_hits() {
    let fixture = Fixture::new();
    let folder = fixture.0.join("inputs/资料");
    fs::write(folder.join("b.txt"), b"second").unwrap();
    fs::write(folder.join("空目录/b.txt"), b"third").unwrap();
    let path = fixture.archive("zip");
    let cancel = Cancellation::default();
    let mut archive = Archive::open(&path, &cancel).unwrap();
    for (name, directory) in [("empty", true), ("empty.txt", false)] {
        let options = EntryEditOptions {
            directory: String::new(),
            selected: vec![],
            action: EntryEdit::Create {
                name: name.into(),
                directory,
            },
        };
        archive = apply_entry_edit(&path, options, archive);
        let id = row_id(&archive, if directory { "empty/" } else { name });
        assert_eq!(archive.entry(id.parse().unwrap()).unwrap().size, 0);
    }
    let draft = fixture.0.join("draft.txt");
    fs::write(&draft, "first edit").unwrap();
    let id = row_id(&archive, "empty.txt").parse().unwrap();
    let save = archive.replace_text_job(id, &draft, None, &cancel).unwrap();
    drop(archive);
    assert_eq!(
        execute(save, &Control::default(), |_| {}).status,
        Status::Succeeded
    );
    archive = Archive::open(&path, &cancel).unwrap();
    let saved = row_id(&archive, "empty.txt").parse().unwrap();
    assert_eq!(
        &*archive.comparison_bytes(saved, &cancel, 100).unwrap(),
        b"first edit"
    );
    let ids = vec![
        row_id(&archive, "资料/b.txt"),
        row_id(&archive, "资料/原文件.txt"),
    ];
    let batch = |names| EntryEditOptions {
        directory: String::new(),
        selected: ids.clone(),
        action: EntryEdit::Batch(names),
    };
    assert_eq!(
        archive
            .edit_entries_job(batch(vec!["x".into(), "x".into()]), &cancel)
            .err(),
        Some("entry_name_exists")
    );
    archive = apply_entry_edit(
        &path,
        batch(vec!["原文件.txt".into(), "b.txt".into()]),
        archive,
    );
    assert_eq!(
        &*archive
            .comparison_bytes(
                row_id(&archive, "资料/b.txt").parse().unwrap(),
                &cancel,
                100
            )
            .unwrap(),
        b"original bytes"
    );
    let options = EntryEditOptions {
        directory: String::new(),
        selected: vec![
            row_id(&archive, "资料/空目录/b.txt"),
            row_id(&archive, "资料/原文件.txt"),
        ],
        action: EntryEdit::SearchDelete,
    };
    archive = apply_entry_edit(&path, options, archive);
    assert!(archive.rows.iter().all(|row| !matches!(
        row.display_name.as_str(),
        "资料/空目录/b.txt" | "资料/原文件.txt"
    )));
    let _ = row_id(&archive, "资料/b.txt");
}

#[test]
fn external_edit_rechecks_the_confirmed_bytes() {
    let fixture = Fixture::new();
    let path = fixture.archive("zip");
    let cancel = Cancellation::default();
    let archive = Archive::open(&path, &cancel).unwrap();
    let draft = fixture.0.join("edit.bin");
    fs::write(&draft, b"one").unwrap();
    let hash = external_digest(&draft).unwrap();
    fs::write(&draft, [0, 255, 1]).unwrap();
    let id = row_id(&archive, "资料/原文件.txt").parse().unwrap();
    let job = |hash: &str| archive.replace_file_job(id, &draft, None, Some(hash), &cancel);
    assert_eq!(job(&hash).err(), Some("source_changed"));
    let result = execute(
        job(&external_digest(&draft).unwrap()).unwrap(),
        &Control::default(),
        |_| {},
    );
    assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    let new = Archive::open(&path, &cancel).unwrap();
    assert_eq!(
        &*new
            .comparison_bytes(result.replacement_entry, &cancel, 16)
            .unwrap(),
        &[0, 255, 1]
    );
}

#[test]
fn maintenance_exact_cleanup_sync_and_history() {
    use maintenance::{Outcome, Request};
    let fixture = Fixture::new();
    fs::write(fixture.0.join("inputs/资料/b.txt"), b"original bytes").unwrap();
    fs::write(fixture.0.join("inputs/资料/c.txt"), b"different data").unwrap();
    let path = fixture.archive("zip");
    let before = fs::read(&path).unwrap();
    let cancel = Cancellation::default();
    let h: history::Shared = Default::default();
    let root = fixture.0.join("inputs");
    let request = |mode, proof: &str, selected: Vec<String>| {
        let archive = Archive::open(&path, &cancel).unwrap();
        Request {
            mode,
            proof: proof.into(),
            path: root.to_string_lossy().into(),
            selected,
        }
        .execute(&archive, &h, &cancel)
    };
    let preview = |mode| {
        let Outcome::Report(v) = request(mode, "", vec![]).unwrap() else {
            panic!()
        };
        serde_json::from_slice::<serde_json::Value>(&v).unwrap()
    };
    let apply = |mode, plan: &serde_json::Value, ids| {
        let Outcome::Apply(job) = request(mode, plan["proof"].as_str().unwrap(), ids).unwrap()
        else {
            panic!()
        };
        let result = execute(job.record(&h), &Control::default(), |_| {});
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
    };
    let groups = preview(4);
    let ids: Vec<_> = groups["groups"][0]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(request(4, groups["proof"].as_str().unwrap(), ids.clone()).is_err());
    apply(4, &groups, vec![ids[0].clone()]);
    assert_eq!(preview(4)["groups"], serde_json::json!([]));
    let reduced = fs::read(&path).unwrap();
    apply(1, &preview(0), vec![]);
    assert_eq!(fs::read(&path).unwrap(), before);
    apply(2, &preview(0), vec![]);
    assert_eq!(fs::read(&path).unwrap(), reduced);
    let stale = preview(5);
    fs::write(root.join("资料/b.txt"), b"altered").unwrap();
    assert!(request(5, stale["proof"].as_str().unwrap(), vec![]).is_err());
    assert_eq!(fs::read(&path).unwrap(), reduced);
    fs::remove_file(root.join("资料/c.txt")).unwrap();
    fs::write(root.join("new.txt"), b"new").unwrap();
    fs::write(root.join("资料/原文件.txt"), b"replacement").unwrap();
    apply(5, &preview(5), vec![]);
    let updated = fs::read(&path).unwrap();
    assert_eq!(preview(5)["changes"], 0);
    let mirror = preview(6);
    assert_eq!(mirror["changes"], 1);
    apply(6, &mirror, vec![]);
    assert_eq!(preview(6)["changes"], 0);
    apply(1, &preview(0), vec![]);
    assert_eq!(fs::read(&path).unwrap(), updated);
    apply(1, &preview(0), vec![]);
    assert_eq!(fs::read(&path).unwrap(), reduced);
    apply(5, &preview(5), vec![]);
    assert_eq!(preview(0)["redo"], serde_json::json!([]));
    let old = preview(0);
    fs::write(&path, &before).unwrap();
    if let Ok(Outcome::Apply(job)) = request(1, old["proof"].as_str().unwrap(), vec![]) {
        let failed = execute(job.record(&h), &Control::default(), |_| {});
        assert_eq!(failed.status, Status::Failed);
    }
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn edited_volumes_stop_on_cancellation_or_sibling_changes_and_rollback_only_our_parts() {
    for scenario in ["cancel", "replace", "append", "tail", "collision"] {
        let fixture = Fixture::new();
        let original = fs::read(fixture.archive("zip")).unwrap();
        let path = |n: usize| fixture.0.join(format!("source.zip.{n:03}"));
        let out = |n: usize| fixture.0.join(format!("copy.zip.{n:03}"));
        for (i, bytes) in original.chunks(64).enumerate() {
            fs::write(path(i + 1), bytes).unwrap();
        }
        let control = Control::default();
        let a = Archive::open(&path(2), &control.cancel).unwrap();
        assert!(!a.can_update());
        let options = Options {
            inputs: vec![fixture.0.join("add/新文件.txt").to_string_lossy().into()],
            directory: String::new(),
            conflict: ConflictPolicy::Ask,
        };
        let job = a
            .volume_edit_job(
                VolumeEdit::Add(options),
                creation::VolumeOutput {
                    name: "copy.zip".into(),
                    target: fixture.0.to_string_lossy().into(),
                    target_identity: None,
                    volume_bytes: 0,
                },
                None,
                &control.cancel,
            )
            .unwrap();
        let mut triggered = false;
        let result = execute(job, &control, |s| {
            if triggered {
                return;
            }
            if scenario == "cancel" && s.status == Status::Verifying {
                triggered = true;
                control.cancel();
            } else if s.status == Status::Committing {
                triggered = true;
                match scenario {
                    "replace" => fs::write(path(2), b"external").unwrap(),
                    "append" => fs::write(path(999), b"external").unwrap(),
                    "tail" => fs::write(out(999), b"external").unwrap(),
                    "collision" => fs::write(out(1), b"external").unwrap(),
                    _ => panic!("unexpected commit"),
                }
            }
        });
        assert!(triggered, "{scenario}: {}", result.error);
        assert_eq!(
            result.status,
            if scenario == "cancel" {
                Status::Cancelled
            } else {
                Status::Failed
            }
        );
        assert_eq!(result.committed_files, 0);
        assert!(!result.outcome_uncertain && !result.cleanup_warning);
        for (i, chunk) in original.chunks(64).enumerate() {
            let expected = if scenario == "replace" && i == 1 {
                &b"external"[..]
            } else {
                chunk
            };
            assert_eq!(fs::read(path(i + 1)).unwrap(), expected);
        }
        let copies: Vec<_> = fs::read_dir(&fixture.0)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("copy.zip.")
            })
            .collect();
        if matches!(scenario, "tail" | "collision") {
            assert_eq!(copies, vec![out(if scenario == "tail" { 999 } else { 1 })]);
            assert_eq!(fs::read(&copies[0]).unwrap(), b"external");
        } else {
            assert!(copies.is_empty(), "{scenario}");
        }
    }
}
