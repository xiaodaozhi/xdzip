// crates/xdzip-runtime/src/checking/tests.rs

use super::*;
use crate::extraction::Password;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use xdzip_codec_api::encode::{
    CreationCodec, EncodeEntry, EncodeError, EncodeInput, EncodeSettings,
};

static NEXT: AtomicU64 = AtomicU64::new(1);
struct Input {
    entries: Vec<EncodeEntry>,
    bytes: Vec<u8>,
}
impl EncodeInput for Input {
    fn entries(&self) -> &[EncodeEntry] {
        &self.entries
    }
    fn open(&self, _: usize) -> Result<Box<dyn Read + '_>, EncodeError> {
        Ok(Box::new(io::Cursor::new(&self.bytes)))
    }
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "xdzip-check-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn archive(&self, bytes: &[u8]) -> Archive {
        let path = self.0.join("input.bin");
        std::fs::write(&path, bytes).unwrap();
        Archive::open(&path, &Cancellation::default()).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn execute(archive: &Archive, control: &Control, mut hook: impl FnMut(&Snapshot)) -> Snapshot {
    let job = archive.check_job(&Cancellation::default()).unwrap();
    let mut terminal = None;
    let mut terminals = 0;
    run(job, 1, control, &mut |s| {
        hook(&s);
        assert_eq!(s.kind, TaskKind::Check);
        assert!(!s.creating && s.target.is_empty() && s.open_path.is_empty());
        assert_eq!(
            (
                s.written_bytes,
                s.committed_bytes,
                s.committed_files,
                s.created_directories
            ),
            (0, 0, 0, 0)
        );
        if s.status.terminal() {
            terminals += 1;
            terminal = Some(s);
        }
    });
    assert_eq!(terminals, 1);
    assert!(!control.respond_password(1, Password::new(String::new()).unwrap()));
    terminal.unwrap()
}
fn fixture(name: &str) -> Archive {
    Archive::open(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(name),
        &Cancellation::default(),
    )
    .unwrap()
}
fn spill(mut archive: Archive) -> Archive {
    let mut index = crate::disk_index::Builder::new().unwrap();
    for row in archive.rows.iter() {
        index.push(row).unwrap();
    }
    archive.disk = Some(index.finish().unwrap());
    archive.rows = Arc::default();
    archive
}

#[test]
fn cancelled_volume_jobs_preserve_existing_files_and_clean_staging() {
    let temp = Temp::new();
    let bytes =
        crate::extraction::password_tests::archive_bytes(&[("file", b"payload", None, false)], 0);
    let input = temp.0.join("source.zip.001");
    let prior = temp.0.join("source.zip");
    std::fs::write(&input, &bytes).unwrap();
    std::fs::write(&prior, b"prior").unwrap();
    let cancel = Cancellation::default();
    let archive = Archive::open(&input, &cancel).unwrap();
    for volume_bytes in [0, 32] {
        let job = archive
            .volume_job(
                crate::creation::VolumeOutput {
                    target: temp.0.to_str().unwrap().into(),
                    target_identity: None,
                    name: "source.zip".into(),
                    volume_bytes,
                },
                &cancel,
            )
            .unwrap();
        let control = Control::default();
        let mut terminal = None;
        run(job, 1, &control, &mut |s| {
            if s.status == Status::Verifying && s.current == "source.zip" {
                control.cancel();
            }
            if s.status.terminal() {
                terminal = Some(s);
            }
        });
        let result = terminal.unwrap();
        assert_eq!(result.status, Status::Cancelled);
        assert_eq!(result.committed_files, 0);
        assert_eq!(std::fs::read(&prior).unwrap(), b"prior");
        assert_eq!(std::fs::read(&input).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 2);
    }
}

#[test]
fn indexed_duplicate_pages_check_the_last_payload_and_stop_on_cancellation() {
    let temp = Temp::new();
    let count = 2 * xdzip_codec_zip::CHECK_PAGE + 1;
    let mut entries = vec![("same", &b""[..], None, false); count];
    entries[count - 1].1 = b"last-payload";
    let mut bytes = crate::extraction::password_tests::archive_bytes(&entries, 0);
    let zip = spill(temp.archive(&bytes));
    let control = Control::default();
    let stopped = execute(&zip, &control, |s| {
        if !s.status.terminal() && s.verified_records > 0 {
            control.cancel();
        }
    });
    assert_eq!(stopped.status, Status::Cancelled);
    assert!((1..count as u64).contains(&stopped.verified_records));
    let job = zip.check_job(&Cancellation::default()).unwrap();
    drop(zip);
    let mut last = None;
    run(job, 1, &Control::default(), &mut |s| last = Some(s));
    let done = last.unwrap();
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(done.verified_records, count as u64);
    assert_eq!(done.verified_bytes, 12);
    assert_eq!(done.details.len(), 128);
    assert_eq!(done.omitted_details, 1);

    let at = bytes
        .windows(12)
        .position(|w| w == b"last-payload")
        .unwrap();
    bytes[at] ^= 1;
    let damaged = spill(temp.archive(&bytes));
    let result = execute(&damaged, &Control::default(), |_| {});
    assert_eq!(result.error, "integrity_error");
    assert_eq!(result.physical_records, count as u64);
    assert_eq!(result.verified_records, count as u64 - 1);
    assert_eq!(result.verified_files, count as u64 - 1);
    assert_eq!(result.verified_bytes, 0);
    assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
}

#[test]
fn indexed_check_enforces_whole_task_quotas_and_frozen_source() {
    for (size, error) in [
        (MAX_FILE_BYTES, "task_quota"),
        (MAX_FILE_BYTES + 1, "file_quota"),
    ] {
        let mut zip = fixture("extract/unix_bundle.zip");
        let row = zip.rows.iter().find(|e| !e.directory).unwrap().clone();
        zip.rows = Arc::new(
            (1..=3u64)
                .map(|id| Entry {
                    id: id.try_into().unwrap(),
                    size,
                    ..row.clone()
                })
                .collect(),
        );
        let result = execute(&spill(zip), &Control::default(), |_| {});
        assert_eq!(result.error, error);
        assert_eq!((result.verified_records, result.read_bytes), (0, 0));
    }
    let temp = Temp::new();
    let bytes =
        crate::extraction::password_tests::archive_bytes(&[("sample", b"abc", None, false)], 0);
    let zip = spill(temp.archive(&bytes));
    let job = zip.check_job(&Cancellation::default()).unwrap();
    std::fs::write(temp.0.join("input.bin"), b"changed").unwrap();
    let mut last = None;
    run(job, 1, &Control::default(), &mut |s| last = Some(s));
    assert_eq!(last.unwrap().error, "source_changed");
}

#[test]
fn indexed_check_preserves_directories_and_authenticates_encrypted_records() {
    let zip = spill(fixture("zip/normal.zip"));
    let done = execute(&zip, &Control::default(), |_| {});
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(done.verified_records, zip.len() as u64);
    assert!(done.verified_files < done.verified_records);
    let temp = Temp::new();
    let bytes = crate::extraction::password_tests::archive_bytes(
        &[
            ("same", b"", None, false),
            ("same", b"secret", Some("ok"), false),
        ],
        8,
    );
    let encrypted = spill(temp.archive(&bytes));
    let control = Control::default();
    let mut prompts = 0;
    let done = execute(&encrypted, &control, |s| {
        if let Some(p) = &s.password_prompt {
            prompts += 1;
            assert!(control.respond_password(p.id, Password::new("ok".into()).unwrap()));
        }
    });
    assert_eq!(done.status, Status::Succeeded, "{}", done.error);
    assert_eq!(prompts, 1);
    assert_eq!((done.verified_records, done.verified_bytes), (2, 6));
}

#[test]
fn whole_zip_checks_empty_duplicate_directory_descriptor_and_link_records_without_output() {
    for name in [
        "extract/stored.zip",
        "extract/deflate.zip",
        "extract/descriptor64.zip",
        "zip/empty.zip",
        "zip/normal.zip",
        "extract/aliases.zip",
        "extract/unix_bundle.zip",
    ] {
        let archive = fixture(name);
        let done = execute(&archive, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded, "{name}: {}", done.error);
        assert_eq!(
            done.verified_files,
            archive.rows.iter().filter(|r| !r.directory).count() as u64
        );
        assert_eq!(
            done.verified_bytes,
            archive
                .rows
                .iter()
                .filter(|r| !r.directory)
                .map(|r| r.size)
                .sum::<u64>()
        );
        assert!(done.read_bytes > 0);
    }
}
#[test]
fn corrupt_payloads_stop_at_first_failure_and_never_count_failed_files() {
    for name in [
        "crc_bad.zip",
        "partial_crc.zip",
        "header_bad.zip",
        "descriptor_bad.zip",
        "descriptor64_bad.zip",
        "no_end.zip",
        "trailing.zip",
        "link_crc.zip",
    ] {
        let archive = fixture(&format!("extract/{name}"));
        let done = execute(&archive, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Failed, "{name}");
        assert_eq!(done.error, "integrity_error", "{name}");
        assert!(done.verified_files < done.files);
        assert!(!done.details.is_empty());
    }
}
#[test]
fn mixed_passwords_retry_with_fresh_tokens_and_authenticate_empty_link_payloads() {
    let temp = Temp::new();
    let bytes = crate::extraction::password_tests::archive_bytes(
        &[
            ("plain", b"data", None, false),
            ("secret", b"private", Some("one"), false),
            ("link", b"secret", Some("two"), true),
            ("empty", b"", Some(""), false),
        ],
        8,
    );
    let archive = temp.archive(&bytes);
    let control = Control::default();
    let mut tokens = Vec::new();
    let done = execute(&archive, &control, |s| {
        if let Some(prompt) = &s.password_prompt {
            assert!(!tokens.contains(&prompt.id));
            tokens.push(prompt.id);
            let password = match prompt.name.as_str() {
                "secret" if !prompt.retry => "incorrect",
                "secret" => "one",
                "link" => "two",
                "empty" => "",
                _ => panic!("unexpected prompt"),
            };
            assert!(control.respond_password(prompt.id, Password::new(password.into()).unwrap()));
            assert!(!control.respond_password(prompt.id, Password::new(password.into()).unwrap()));
        }
    });
    assert_eq!(done.status, Status::Succeeded);
    assert_eq!(done.verified_files, 4);
    assert!(tokens.len() >= 4);
    assert_eq!(std::fs::read(temp.0.join("input.bin")).unwrap(), bytes);
    assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
}
#[test]
fn password_wait_cancellation_and_retry_exhaustion_are_terminal() {
    let temp = Temp::new();
    let bytes = crate::extraction::password_tests::archive_bytes(
        &[("secret", b"private", Some("one"), false)],
        0,
    );
    let archive = temp.archive(&bytes);
    let control = Control::default();
    let done = execute(&archive, &control, |s| {
        if s.password_prompt.is_some() {
            control.cancel();
        }
    });
    assert_eq!(done.status, Status::Cancelled);
    assert_eq!(done.verified_files, 0);
    let control = Control::default();
    let mut prompts = 0;
    let done = execute(&archive, &control, |s| {
        if let Some(prompt) = &s.password_prompt {
            prompts += 1;
            assert!(
                control.respond_password(prompt.id, Password::new("incorrect".into()).unwrap())
            );
        }
    });
    assert_eq!(done.error, "wrong_password");
    assert_eq!(prompts, 10);
    assert_eq!(done.verified_files, 0);
}

#[test]
fn aes_authentication_damage_is_not_retried_as_a_password_error() {
    let temp = Temp::new();
    let mut bytes = crate::extraction::password_tests::archive_bytes(
        &[("secret", b"private", Some("one"), false)],
        0,
    );
    let central = bytes.windows(4).position(|b| b == b"PK\x01\x02").unwrap();
    let packed = u32::from_le_bytes(bytes[central + 20..central + 24].try_into().unwrap()) as usize;
    let name = u16::from_le_bytes(bytes[26..28].try_into().unwrap()) as usize;
    let extra = u16::from_le_bytes(bytes[28..30].try_into().unwrap()) as usize;
    bytes[30 + name + extra + packed - 1] ^= 1;
    let archive = temp.archive(&bytes);
    let control = Control::default();
    let mut prompts = 0;
    let done = execute(&archive, &control, |s| {
        if let Some(prompt) = &s.password_prompt {
            prompts += 1;
            assert!(control.respond_password(prompt.id, Password::new("one".into()).unwrap()));
        }
    });
    assert_eq!(prompts, 1);
    assert_eq!(done.status, Status::Failed);
    assert_eq!(done.error, "integrity_error");
    assert_eq!(done.verified_files, 0);
}
#[test]
fn tar_and_gzip_check_one_complete_stream_without_writing() {
    let input = Input {
        entries: vec![EncodeEntry {
            name: "folder/data".into(),
            directory: false,
            size: 5,
            modified_unix: 0,
        }],
        bytes: b"hello".to_vec(),
    };
    for gzip in [false, true] {
        let temp = Temp::new();
        let mut bytes = Vec::new();
        xdzip_codec_tar::TarCodec {
            filter: if gzip {
                xdzip_codec_tar::Filter::Gzip
            } else {
                xdzip_codec_tar::Filter::Identity
            },
        }
        .encode(
            &input,
            &mut bytes,
            EncodeSettings {
                solid: false,
                encrypt_headers: false,
                method: if gzip { "deflate" } else { "store" },
                level: 6,
                password: None,
            },
            &Cancellation::default(),
            &mut |_| {},
        )
        .unwrap();
        let archive = temp.archive(&bytes);
        let done = execute(&archive, &Control::default(), |_| {});
        assert_eq!(done.status, Status::Succeeded);
        assert_eq!(done.verified_files, 1);
        assert_eq!(done.verified_bytes, 5);
        assert_eq!(done.read_bytes, bytes.len() as u64);
        assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
        assert_eq!(std::fs::read(temp.0.join("input.bin")).unwrap(), bytes);
    }
}
#[test]
fn queued_source_changes_cancellation_and_declared_quotas_cannot_pass() {
    let temp = Temp::new();
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/stored.zip"),
    )
    .unwrap();
    let archive = temp.archive(&bytes);
    let job = archive.check_job(&Cancellation::default()).unwrap();
    let mut changed = bytes.clone();
    changed.push(0);
    std::fs::write(temp.0.join("input.bin"), changed).unwrap();
    let mut done = None;
    run(job, 7, &Control::default(), &mut |s| {
        if s.status.terminal() {
            done = Some(s);
        }
    });
    assert_eq!(done.unwrap().error, "source_changed");
    let mut archive = temp.archive(&bytes);
    Arc::make_mut(&mut archive.rows)[0].size = u64::MAX;
    let done = execute(&archive, &Control::default(), |_| {});
    assert_eq!(done.error, "file_quota");
    assert_eq!(done.read_bytes, 0);
    let control = Control::default();
    control.cancel();
    let done = execute(&archive, &control, |_| {});
    assert_eq!(done.status, Status::Cancelled);
    assert_eq!(done.read_bytes, 0);
}

#[test]
fn service_check_keeps_password_and_task_identity_after_source_session_closes() {
    use crate::service::{self, Command, Payload, Rejection};
    use std::sync::mpsc;
    use std::time::Duration;
    let temp = Temp::new();
    let bytes = crate::extraction::password_tests::archive_bytes(
        &[("secret", b"private", Some("one"), false)],
        0,
    );
    std::fs::write(temp.0.join("input.zip"), bytes).unwrap();
    let (client, mut receiver) = service::start().unwrap();
    let (tx, rx) = mpsc::channel();
    let listener = std::thread::spawn(move || {
        while let Some(event) = receiver.receive() {
            if tx.send(event).is_err() {
                break;
            }
        }
    });
    fn submit(client: &service::Client, mut command: impl FnMut() -> Command) -> u64 {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match client.submit(command()) {
                Ok(id) => break id,
                Err(Rejection::Busy) if Instant::now() < until => std::thread::yield_now(),
                other => panic!("{other:?}"),
            }
        }
    }
    let input = temp.0.join("input.zip").to_string_lossy().into_owned();
    let open = submit(&client, || Command::Open(input.clone()));
    let mut session = 0;
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if let Payload::Page { session: id, .. } = event.payload {
            session = id;
        }
        if event.request == open && matches!(event.payload, Payload::Finished("")) {
            break;
        }
    }
    assert!(session > 0);
    let request = submit(&client, || Command::Check { session });
    let (mut task, mut prompt) = (0, 0);
    let mut accepted = false;
    while task == 0 || prompt == 0 || !accepted {
        let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        match event.payload {
            Payload::TaskAccepted(id) if event.request == request => {
                task = id;
                accepted = true;
            }
            Payload::Task(s) => {
                if let Some(p) = s.password_prompt {
                    task = s.id;
                    prompt = p.id;
                }
            }
            _ => {}
        }
    }
    let close = submit(&client, || Command::CloseSession(session));
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if event.request == close && matches!(event.payload, Payload::Finished("")) {
            break;
        }
    }
    assert!(
        client
            .respond_password(task, prompt + 1, Password::new("one".into()).unwrap())
            .is_err()
    );
    assert!(
        client
            .respond_password(task, prompt, Password::new("one".into()).unwrap())
            .is_ok()
    );
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if let Payload::Task(s) = event.payload
            && s.status.terminal()
        {
            assert_eq!(s.id, task);
            assert_eq!(s.kind, TaskKind::Check);
            assert_eq!(s.session, session);
            assert_eq!(s.status, Status::Succeeded);
            assert_eq!(s.verified_files, 1);
            break;
        }
    }
    client.shutdown();
    loop {
        if matches!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap().payload,
            Payload::ShutdownReady
        ) {
            break;
        }
    }
    listener.join().unwrap();
    assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
}

#[test]
fn discovered_manifests_are_scoped_and_require_an_explicit_choice() {
    use crate::hashing::Request;
    let cancel = Cancellation::default();
    let temp = Temp::new();
    let mut bytes = Vec::new();
    for (name, data) in [
        ("docs/data.txt", "abc"),
        (
            "docs/checksums.sfv",
            "data.txt 352441C2\nmissing.txt 00000000\n",
        ),
        ("docs/mismatch.sfv", "data.txt 00000000\n"),
        ("docs/unsafe.sfv", "../data.txt 352441C2\n"),
        ("docs/dup.sfv", "data.txt 352441C2\nDATA.TXT 352441C2\n"),
        ("docs/shadow.sfv", "case.txt 352441C2\n"),
        ("docs/case.txt", "abc"),
        ("docs/CASE.txt", "abc"),
    ] {
        let input = Input {
            entries: vec![EncodeEntry {
                name: name.into(),
                directory: false,
                size: data.len() as u64,
                modified_unix: 0,
            }],
            bytes: data.as_bytes().to_vec(),
        };
        let mut block = Vec::new();
        xdzip_codec_tar::TarCodec {
            filter: xdzip_codec_tar::Filter::Identity,
        }
        .encode(
            &input,
            &mut block,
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
        bytes.extend_from_slice(&block[..1024]);
    }
    bytes.extend([0; 1024]);
    let a = temp.archive(&bytes);
    let sums = temp.0.join("input.bin.sfv");
    std::fs::write(
        &sums,
        format!(
            "input.bin {:08X}\nunrelated.txt 00000000\n",
            crc32fast::hash(&bytes)
        ),
    )
    .unwrap();
    let run = |id: &str| -> Result<serde_json::Value, &'static str> {
        let req = Request {
            session: Some(a.key().session.get()),
            discover: true,
            check: id.to_owned(),
            ..Default::default()
        };
        Ok(serde_json::from_slice(&req.run(Some(&a), &cancel)?).unwrap())
    };
    let choices = run("").unwrap();
    assert!(choices.get("entries").is_none());
    assert_eq!(choices["candidates"].as_array().unwrap().len(), 6);
    let external = run("beside:input.bin.sfv").unwrap();
    assert_eq!(external["entries"].as_array().unwrap().len(), 1);
    assert_eq!(external["entries"][0]["status"], "ok");
    let internal = run("inside:docs/checksums.sfv").unwrap();
    assert_eq!(internal["entries"][0]["status"], "ok");
    assert_eq!(internal["entries"][1]["status"], "missing");
    assert_eq!(
        run("inside:docs/mismatch.sfv").unwrap()["entries"][0]["status"],
        "mismatch"
    );
    assert_eq!(run("inside:docs/unsafe.sfv"), Err("unsafe_name"));
    assert_eq!(run("inside:docs/dup.sfv"), Err("input_collision"));
    assert_eq!(run("inside:docs/shadow.sfv"), Err("input_collision"));
    assert_eq!(run("beside:../input.bin.sfv"), Err("invalid_manifest"));
    std::fs::remove_file(&sums).unwrap();
    assert_eq!(run("beside:input.bin.sfv"), Err("invalid_manifest"));
    cancel.cancel();
    assert_eq!(run(""), Err("cancelled"));
}
