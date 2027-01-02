// crates/xdzip-runtime/src/native_backend_tests.rs

//! Real isolated-worker tasks. Opt in after building the locked worker.
use crate::{Archive, checking, creation, extraction, updating};
use extraction::{ConflictPolicy, Control, Snapshot, Status};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use xdzip_codec_api::{
    Cancellation, Format, ScanError,
    payload::{DecodeError, DecodedSink},
};
static NEXT: AtomicU64 = AtomicU64::new(0);

#[path = "../../../tests/support/rar_cmt_time.rs"]
mod rar_cmt_time;

#[test]
#[ignore = "requires built isolated worker and verified public RAR comment fixtures"]
fn rar_comments_reach_query_pages_with_opening_password() {
    use crate::query::{QueryRequest, QueryRow};
    let root = PathBuf::from(std::env::var_os("XDZIP_RAR_COMMENT_FIXTURES").unwrap());
    let control = Cancellation::default();
    for (name, password, expected) in [
        (
            "rar202-comment-nopsw.rar",
            None,
            ["file1comment", "file2comment"],
        ),
        (
            "rar3-comment-plain.rar",
            None,
            ["Comment1v2\n", "Comment2v2\n"],
        ),
        (
            "rar3-comment-hpsw.rar",
            Some("password"),
            ["Comment1v2\n", "Comment2v2\n"],
        ),
        (
            "rar3-comment-psw.rar",
            Some("password"),
            ["Comment1v2\n", "Comment2v2\n"],
        ),
    ] {
        let secret = password.map(|value| extraction::Password::new(value.into()).unwrap());
        let mut archive = Archive::open_with_password(&root.join(name), &control, secret).unwrap();
        let page = archive
            .query_page(
                QueryRequest {
                    directory: "",
                    text: "",
                    sort: 0,
                    offset: 0,
                    expected: None,
                    generation: 1,
                },
                &control,
            )
            .unwrap();
        assert_eq!(page.rows.len(), 2, "{name}");
        for (row, text) in page.rows.iter().zip(expected) {
            let QueryRow::Physical(entry) = row else {
                panic!("expected file row");
            };
            assert!(entry.details.comment_utf8);
            assert_eq!(entry.details.comment, text.as_bytes(), "{name}");
        }
    }
    let mut archive = Archive::open(&root.join("FCOMM.RAR"), &control).unwrap();
    let page = archive
        .query_page(
            QueryRequest {
                directory: "",
                text: "",
                sort: 0,
                offset: 0,
                expected: None,
                generation: 1,
            },
            &control,
        )
        .unwrap();
    let QueryRow::Physical(entry) = &page.rows[0] else {
        panic!("expected file row");
    };
    assert_eq!(entry.details.comment, b"FCOM\r\n");

    let fixture = Fixture::new();
    let path = fixture.0.join("encrypted-cmt-time.rar");
    std::fs::write(
        &path,
        rar_cmt_time::encrypted_comment(b"opaque\x00\x00metadata"),
    )
    .unwrap();
    for (password, expected) in [
        ("password", b"This is from b.txt".as_slice()),
        ("wrong", b"".as_slice()),
    ] {
        let secret = extraction::Password::new(password.into()).unwrap();
        let mut archive = Archive::open_with_password(&path, &control, Some(secret)).unwrap();
        let page = archive
            .query_page(
                QueryRequest {
                    directory: "",
                    text: "",
                    sort: 0,
                    offset: 0,
                    expected: None,
                    generation: 1,
                },
                &control,
            )
            .unwrap();
        let QueryRow::Physical(entry) = &page.rows[0] else {
            panic!("expected file row")
        };
        assert_eq!(entry.details.comment, expected);
    }
}

#[test]
#[ignore = "requires built isolated worker"]
fn rar_comment_page_budget_preserves_every_physical_row() {
    use crate::query::{QueryRequest, QueryRow};
    use xdzip_compression::crc32;
    fn block(kind: u8, flags: u16, fields: &[u8]) -> Vec<u8> {
        let mut body = vec![kind];
        body.extend(flags.to_le_bytes());
        body.extend(((7 + fields.len()) as u16).to_le_bytes());
        body.extend(fields);
        let mut result = (crc32(&body) as u16).to_le_bytes().to_vec();
        result.extend(body);
        result
    }
    let mut bytes = b"Rar!\x1a\x07\x00".to_vec();
    bytes.extend(block(0x73, 0, &[0; 6]));
    for number in 0..40 {
        let name = format!("file{number:02}.txt");
        let text = vec![b'a' + number as u8 % 26; 32768];
        let mut child_fields = (text.len() as u16).to_le_bytes().to_vec();
        child_fields.extend([20, 0x30]);
        child_fields.extend((crc32(&text) as u16).to_le_bytes());
        child_fields.extend(&text);
        let mut child = block(0x75, 0, &child_fields);
        let checksum = crc32(&child[2..13]) as u16;
        child[..2].copy_from_slice(&checksum.to_le_bytes());
        let mut fields = vec![0; 8];
        fields.push(2);
        fields.extend(0u32.to_le_bytes());
        fields.extend(0x58210000u32.to_le_bytes());
        fields.extend([20, 0x30]);
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend(0x20u32.to_le_bytes());
        fields.extend(name.as_bytes());
        let mut parent = block(0x74, 0x8008, &fields);
        let full = (parent.len() + child.len()) as u16;
        parent[5..7].copy_from_slice(&full.to_le_bytes());
        let checksum = crc32(&parent[2..]) as u16;
        parent[..2].copy_from_slice(&checksum.to_le_bytes());
        parent.extend(child);
        bytes.extend(parent);
    }
    bytes.extend(block(0x7b, 0, &[]));
    let fixture = Fixture::new();
    let path = fixture.0.join("comments.rar");
    std::fs::write(&path, bytes).unwrap();
    let control = Cancellation::default();
    let mut archive = Archive::open(&path, &control).unwrap();
    let mut offset = 0u64;
    let mut key = None;
    while offset < 40 {
        let page = archive
            .query_page(
                QueryRequest {
                    directory: "",
                    text: "",
                    sort: 0,
                    offset,
                    expected: key,
                    generation: 1,
                },
                &control,
            )
            .unwrap();
        assert!(!page.rows.is_empty());
        key = Some(page.key);
        for row in &page.rows {
            let QueryRow::Physical(entry) = row else {
                panic!("expected physical file");
            };
            assert_eq!(entry.details.comment.len(), 32768);
        }
        offset += page.rows.len() as u64;
        assert!(offset <= 40);
    }
    assert_eq!(offset, 40);
}
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "xdzip-native-tasks-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("input/empty")).unwrap();
        std::fs::create_dir(root.join("output")).unwrap();
        std::fs::write(root.join("input/first.txt"), b"first known bytes").unwrap();
        std::fs::write(root.join("input/second.txt"), "Unicode 内容".repeat(500)).unwrap();
        Self(root)
    }
    fn create(
        &self,
        name: &str,
        method: u16,
        solid: bool,
        password: bool,
        headers: bool,
        volume: u64,
    ) -> Snapshot {
        let options = creation::Options {
            exclusions: Default::default(),
            inputs: vec![self.0.join("input").to_string_lossy().into()],
            target: self.0.join("output").to_string_lossy().into(),
            name: name.into(),
            method,
            level: 6,
            conflict: ConflictPolicy::Ask,
            sha256_manifest: false,
            volume_bytes: volume,
            solid,
            encrypt_headers: headers,
            password: password.then(|| creation::Password::new("password".into()).unwrap()),
        };
        assert!(options.bounded());
        task(false, |control, publish| {
            creation::run(
                creation::Job {
                    target_identity: None,
                    input_selection: None,
                    options,
                },
                1,
                control,
                publish,
            )
        })
    }
    fn extract(&self, archive: &Archive, label: &str, mixed: bool) -> Snapshot {
        let target = self.0.join(label);
        std::fs::create_dir(&target).unwrap();
        let job = archive
            .extraction_job(
                extraction::Options {
                    target: target.to_string_lossy().into(),
                    all: true,
                    selected: vec![],
                    directory: String::new(),
                    create_folder: false,
                    shell_layout: 0,
                    conflict: ConflictPolicy::Ask,
                    allow_high_ratio: true,
                },
                &Default::default(),
            )
            .unwrap();
        task(mixed, |control, publish| {
            extraction::run(job, 2, control, publish)
        })
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn task(mixed: bool, run: impl FnOnce(&Control, &mut dyn FnMut(Snapshot))) -> Snapshot {
    let control = Control::default();
    let mut terminal = None;
    let mut count = 0;
    run(&control, &mut |snapshot| {
        if let Some(prompt) = &snapshot.password_prompt {
            let secret = if mixed && prompt.name.ends_with("d.txt") {
                "password2"
            } else {
                "password"
            };
            assert!(
                control
                    .respond_password(prompt.id, extraction::Password::new(secret.into()).unwrap())
            );
        }
        if snapshot.status.terminal() {
            terminal = Some(snapshot);
            count += 1;
        }
    });
    assert_eq!(count, 1);
    let result = terminal.unwrap();
    assert_eq!(
        result.status,
        Status::Succeeded,
        "{} kind={:?} format={} current={} verified={} read={} decoded={}",
        result.error,
        result.kind,
        result.format,
        result.current,
        result.verified_files,
        result.read_bytes,
        result.decoded_bytes
    );
    result
}
pub(super) fn check(archive: &Archive, mixed: bool) -> Snapshot {
    let job = archive.check_job(&Default::default()).unwrap();
    let result = task(mixed, |control, publish| {
        checking::run(job, 3, control, publish)
    });
    assert_eq!(
        (
            result.written_bytes,
            result.committed_bytes,
            result.committed_files
        ),
        (0, 0, 0)
    );
    result
}
pub(crate) fn known_contents(archive: &Archive) -> BTreeMap<String, Vec<u8>> {
    struct Sink(Vec<u8>);
    impl DecodedSink for Sink {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }
    let control = Cancellation::default();
    let mut source = archive.source.fork().unwrap();
    let mut reader = crate::formats::codec(archive.format)
        .open_payload_with_password(
            &mut source,
            &archive.rows,
            &control,
            archive.password.as_ref().map(extraction::Password::expose),
        )
        .unwrap();
    let mut result = BTreeMap::new();
    for row in archive.rows.iter().filter(|row| !row.directory) {
        let mut sink = Sink(Vec::new());
        reader
            .decode_with_password(
                row,
                &mut sink,
                &control,
                archive.password.as_ref().map(extraction::Password::expose),
            )
            .unwrap();
        result.insert(
            String::from_utf8(row.name_bytes().to_vec()).unwrap(),
            sink.0,
        );
    }
    result
}
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/native-archives")
        .join(name)
}
#[test]
#[ignore = "requires built isolated codec worker"]
fn seven_zip_create_open_check_extract_header_password_and_split() {
    for (method, solid, encrypted, headers, volume) in [
        (0, false, false, false, 0),
        (32, false, false, false, 0),
        (32, true, false, false, 0),
        (32, true, true, false, 0),
        (32, true, true, true, 0),
        (32, true, true, true, 64),
    ] {
        let f = Fixture::new();
        let created = f.create("archive.7z", method, solid, encrypted, headers, volume);
        let path = if volume == 0 {
            f.0.join("output/archive.7z")
        } else {
            assert!(created.output_parts > 1);
            f.0.join("output/archive.7z.002")
        };
        let archive = if headers {
            assert!(matches!(
                Archive::open(&path, &Default::default()),
                Err(ScanError::PasswordRequired)
            ));
            assert!(matches!(
                Archive::open_with_password(
                    &path,
                    &Default::default(),
                    Some(extraction::Password::new("wrong".into()).unwrap())
                ),
                Err(ScanError::PasswordOrIntegrity)
            ));
            Archive::open_with_password(
                &path,
                &Default::default(),
                Some(extraction::Password::new("password".into()).unwrap()),
            )
            .unwrap()
        } else {
            Archive::open(&path, &Default::default()).unwrap()
        };
        assert_eq!(archive.format(), Format::SevenZip);
        assert_eq!(archive.can_update(), volume == 0);
        assert_eq!(check(&archive, false).verified_files, 2);
        assert_eq!(f.extract(&archive, "decoded", false).committed_files, 2);
        assert_eq!(
            std::fs::read(f.0.join("decoded/input/first.txt")).unwrap(),
            b"first known bytes"
        );
        assert_eq!(
            std::fs::read(f.0.join("decoded/input/second.txt")).unwrap(),
            "Unicode 内容".repeat(500).as_bytes()
        );
        assert!(f.0.join("decoded/input/empty").is_dir());
    }
}
#[test]
#[ignore = "requires built isolated codec worker"]
fn seven_zip_protected_update_preserves_name_visibility_and_all_payloads() {
    for headers in [false, true] {
        let f = Fixture::new();
        f.create("archive.7z", 32, true, true, headers, 0);
        let path = f.0.join("output/archive.7z");
        let input = f.0.join("new.txt");
        std::fs::write(&input, b"new bytes").unwrap();
        let open = || {
            Archive::open_with_password(
                &path,
                &Default::default(),
                headers.then(|| extraction::Password::new("password".into()).unwrap()),
            )
            .unwrap()
        };
        let archive = open();
        assert!(archive.can_update());
        let options = updating::Options {
            inputs: vec![input.to_string_lossy().into()],
            directory: String::new(),
            conflict: ConflictPolicy::Ask,
        };
        let job = archive.update_job(options, &Default::default()).unwrap();
        drop(archive);
        task(false, |control, publish| {
            updating::run(job, 4, control, publish)
        });
        assert_eq!(
            matches!(
                Archive::open(&path, &Default::default()),
                Err(ScanError::PasswordRequired)
            ),
            headers
        );
        let updated = open();
        assert!(updated.can_update());
        assert_eq!(check(&updated, false).verified_files, 3);
        assert_eq!(f.extract(&updated, "decoded", false).committed_files, 3);
        assert_eq!(
            std::fs::read(f.0.join("decoded/new.txt")).unwrap(),
            b"new bytes"
        );
        let cancel = Default::default();
        assert!(
            updated
                .protection_job(
                    Some(creation::Password::new("changed".into()).unwrap()),
                    false,
                    false,
                    &cancel
                )
                .is_err()
        );
        let job = updated
            .protection_job(
                Some(creation::Password::new("changed".into()).unwrap()),
                !headers,
                true,
                &cancel,
            )
            .unwrap();
        drop(updated);
        task(false, |control, publish| {
            updating::run(job, 5, control, publish)
        });
        assert_eq!(
            matches!(
                Archive::open(&path, &cancel),
                Err(ScanError::PasswordRequired)
            ),
            !headers
        );
        let changed = Archive::open_with_password(
            &path,
            &cancel,
            Some(extraction::Password::new("changed".into()).unwrap()),
        )
        .unwrap();
        assert_eq!(check(&changed, false).verified_files, 3);
        let job = changed.protection_job(None, false, true, &cancel).unwrap();
        drop(changed);
        task(false, |control, publish| {
            updating::run(job, 6, control, publish)
        });
        let clear = Archive::open(&path, &cancel).unwrap();
        assert!(clear.rows.iter().all(|r| !r.encrypted));
        assert_eq!(check(&clear, false).verified_files, 3);
    }
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn seven_zip_solid_add_replace_move_and_cancel_preserve_transactions() {
    let f = Fixture::new();
    f.create("archive.7z", 32, true, false, false, 0);
    let path = f.0.join("output/archive.7z");
    let original = std::fs::read(&path).unwrap();
    std::fs::write(f.0.join("new.txt"), b"new file").unwrap();
    let archive = Archive::open(&path, &Default::default()).unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&archive.analyze(&Default::default()).unwrap()).unwrap();
    assert_eq!(report["total"]["unknown_packed"], 2);
    assert!(report["total"]["packed_size"].is_null());
    assert!(report["low_savings"].as_array().unwrap().is_empty());
    let options = updating::Options {
        inputs: vec![f.0.join("new.txt").to_string_lossy().into()],
        directory: String::new(),
        conflict: ConflictPolicy::Overwrite,
    };
    let cancelled = Control::default();
    cancelled.cancel();
    let mut result = None;
    updating::run(
        archive
            .update_job(options.clone(), &Default::default())
            .unwrap(),
        4,
        &cancelled,
        &mut |s| {
            if s.status.terminal() {
                result = Some(s);
            }
        },
    );
    assert_eq!(result.unwrap().status, Status::Cancelled);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let damaged_path = f.0.join("output/damaged.7z");
    let mut damaged = original.clone();
    damaged[32] ^= 1;
    std::fs::write(&damaged_path, &damaged).unwrap();
    let broken = Archive::open(&damaged_path, &Default::default()).unwrap();
    let mut failed = None;
    updating::run(
        broken
            .update_job(options.clone(), &Default::default())
            .unwrap(),
        8,
        &Control::default(),
        &mut |s| {
            if s.status.terminal() {
                failed = Some(s);
            }
        },
    );
    let failed = failed.unwrap();
    assert_eq!(failed.status, Status::Failed);
    assert_eq!(failed.committed_files, 0);
    assert_eq!(failed.leftovers, 0);
    assert_eq!(std::fs::read(&damaged_path).unwrap(), damaged);
    task(false, |control, publish| {
        updating::run(
            archive
                .update_job(options.clone(), &Default::default())
                .unwrap(),
            5,
            control,
            publish,
        )
    });
    let after_add = std::fs::read(&path).unwrap();
    std::fs::write(f.0.join("new.txt"), b"replacement bytes").unwrap();
    let archive = Archive::open(&path, &Default::default()).unwrap();
    let mut duplicate = None;
    updating::run(
        archive.update_job(options, &Default::default()).unwrap(),
        6,
        &Control::default(),
        &mut |snapshot| {
            if snapshot.status.terminal() {
                duplicate = Some(snapshot);
            }
        },
    );
    let duplicate = duplicate.unwrap();
    assert_eq!(duplicate.status, Status::Failed);
    assert_eq!(duplicate.error, "name_collision");
    assert_eq!(std::fs::read(&path).unwrap(), after_add);
    let archive = Archive::open(&path, &Default::default()).unwrap();
    let selected = archive
        .rows
        .iter()
        .find(|r| r.name_bytes() == b"new.txt")
        .unwrap()
        .id
        .get()
        .to_string();
    let target = archive
        .rows
        .iter()
        .find(|r| r.name_bytes() == b"input/")
        .unwrap()
        .id
        .get()
        .to_string();
    let options = updating::MoveOptions {
        selected: vec![selected],
        directory: String::new(),
        target,
        conflict: ConflictPolicy::Ask,
    };
    task(false, |control, publish| {
        updating::run(
            archive.move_job(options, &Default::default()).unwrap(),
            7,
            control,
            publish,
        )
    });
    let archive = Archive::open(&path, &Default::default()).unwrap();
    let contents = known_contents(&archive);
    assert_eq!(contents["input/new.txt"], b"new file");
    assert_eq!(contents["input/first.txt"], b"first known bytes");
    assert!(!contents.contains_key("new.txt"));
    check(&archive, false);
}
#[test]
#[ignore = "requires built isolated codec worker"]
fn rar4_rar5_encrypted_headers_and_mixed_content_are_read_only() {
    for (name, headers, mixed) in [
        ("test_read_format_rar4_encrypted.rar", false, true),
        ("test_read_format_rar4_encrypted_filenames.rar", true, false),
        ("test_read_format_rar5_encrypted.rar", false, true),
        ("test_read_format_rar5_encrypted_filenames.rar", true, false),
        ("test_read_format_rar5_solid_encrypted.rar", false, false),
        (
            "test_read_format_rar5_solid_encrypted_filenames.rar",
            true,
            false,
        ),
    ] {
        let f = Fixture::new();
        let path = fixture(name);
        let archive = if headers {
            assert!(
                matches!(
                    Archive::open(&path, &Default::default()),
                    Err(ScanError::PasswordRequired)
                ),
                "{name}"
            );
            Archive::open_with_password(
                &path,
                &Default::default(),
                Some(extraction::Password::new("password".into()).unwrap()),
            )
            .unwrap()
        } else {
            Archive::open(&path, &Default::default()).unwrap()
        };
        assert_eq!(archive.format(), Format::Rar);
        assert!(!archive.can_update());
        assert_eq!(check(&archive, mixed).verified_files, 4, "{name}");
        assert_eq!(
            f.extract(&archive, "decoded", mixed).committed_files,
            4,
            "{name}"
        );
        for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
            assert_eq!(
                std::fs::read(f.0.join("decoded").join(name)).unwrap(),
                format!("This is from {name}").as_bytes()
            );
        }
    }
}
#[test]
#[ignore = "requires built isolated codec worker"]
fn rar5_solid_volumes_open_from_every_part_and_check_without_output() {
    for index in 1..=4 {
        let path = fixture(&format!(
            "test_read_format_rar5_multiarchive_solid.part{index:02}.rar"
        ));
        let archive = Archive::open(&path, &Default::default()).unwrap();
        assert_eq!(archive.format(), Format::Rar);
        assert!(archive.source.is_split());
        assert!(!archive.can_update());
        let result = check(&archive, false);
        assert!(result.verified_files > 0 && result.verified_bytes > 0);
        assert!(result.decoded_bytes >= result.verified_bytes);
    }
}

#[test]
#[ignore = "requires built Rust worker and public PPM/legacy fixture environment"]
fn rust_rar_auxiliary_initialization_does_not_trigger_ratio_or_public_byte_counters() {
    let ppm = PathBuf::from(std::env::var_os("XDZIP_RAR_PPM_FIXTURE").expect("public PPM fixture"));
    let legacy =
        PathBuf::from(std::env::var_os("XDZIP_RAR_LEGACY_FIXTURE").expect("public legacy fixture"));
    for (path, size) in [
        (fixture("test_read_format_rar_compress_normal.rar"), 20),
        (ppm, 20),
        (legacy, 87),
    ] {
        let f = Fixture::new();
        let archive = if size == 87 {
            let secret =
                std::env::var("XDZIP_RAR_FIXTURE_PASSWORD").expect("public fixture password");
            Archive::open_with_password(
                &path,
                &Default::default(),
                Some(extraction::Password::new(secret).unwrap()),
            )
            .unwrap()
        } else {
            Archive::open(&path, &Default::default()).unwrap()
        };
        assert_eq!(archive.format(), Format::Rar);
        if archive.rows.iter().filter(|row| !row.directory).count() == 1 {
            let checked = check(&archive, false);
            assert_eq!(
                (
                    checked.verified_files,
                    checked.verified_bytes,
                    checked.decoded_bytes
                ),
                (1, size, size)
            );
        }
        let row = archive
            .rows
            .iter()
            .find(|row| {
                !row.directory
                    && !row.link
                    && (size == 87 || row.name_bytes() == b"testdir/test.txt")
            })
            .unwrap();
        let target = f.0.join("small-rar");
        std::fs::create_dir(&target).unwrap();
        let job = archive
            .extraction_job(
                extraction::Options {
                    target: target.to_string_lossy().into(),
                    all: false,
                    selected: vec![row.id.get().to_string()],
                    directory: String::new(),
                    create_folder: false,
                    shell_layout: 0,
                    conflict: ConflictPolicy::Ask,
                    allow_high_ratio: false,
                },
                &Default::default(),
            )
            .unwrap();
        let result = task(false, |control, publish| {
            extraction::run(job, 2, control, publish)
        });
        assert_eq!(
            (
                result.decoded_bytes,
                result.written_bytes,
                result.committed_bytes
            ),
            (size, size, size)
        );
        assert_eq!(result.committed_files, 1);
        let output =
            std::fs::read(target.join(std::str::from_utf8(row.name_bytes()).unwrap())).unwrap();
        if size == 20 {
            assert_eq!(output, b"test text document\r\n");
        } else {
            assert_eq!(Some(&output), known_contents(&archive).values().next());
        }
    }
}

#[test]
#[ignore = "requires built Rust worker and XDZIP_RAR_LARGE_PPM_FIXTURE"]
fn rust_rar_large_ppm_check_keeps_decoded_work_separate_from_initialization() {
    let path = PathBuf::from(
        std::env::var_os("XDZIP_RAR_LARGE_PPM_FIXTURE").expect("public PPM conversion fixture"),
    );
    let archive = Archive::open(&path, &Default::default()).unwrap();
    assert_eq!(archive.format(), Format::Rar);
    let checked = check(&archive, false);
    assert_eq!(
        (
            checked.verified_files,
            checked.verified_bytes,
            checked.decoded_bytes
        ),
        (1, 241_647_978, 241_647_978)
    );
    assert_eq!((checked.written_bytes, checked.committed_bytes), (0, 0));
}

#[test]
#[ignore = "requires Rust worker and XDZIP_RAR_UNKNOWN_FIXTURE"]
fn rust_rar_unknown_size_check_refuses_before_password_and_output() {
    let path = PathBuf::from(
        std::env::var_os("XDZIP_RAR_UNKNOWN_FIXTURE").expect("fixed unknown-size RAR fixture"),
    );
    let archive = Archive::open(&path, &Default::default()).unwrap();
    assert!(!archive.rows[0].size_known);
    let job = archive.check_job(&Default::default()).unwrap();
    let mut terminal = None;
    checking::run(job, 3, &Default::default(), &mut |snapshot| {
        assert!(!snapshot.total_known);
        assert!(snapshot.password_prompt.is_none());
        if snapshot.status.terminal() {
            terminal = Some(snapshot);
        }
    });
    let result = terminal.unwrap();
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.error, "unsupported_feature");
    assert_eq!(
        (
            result.decoded_bytes,
            result.written_bytes,
            result.verified_bytes,
            result.committed_bytes
        ),
        (0, 0, 0, 0)
    );
    let f = Fixture::new();
    let target = f.0.join("unknown-output");
    std::fs::create_dir(&target).unwrap();
    assert!(matches!(
        archive.extraction_job(
            extraction::Options {
                target: target.to_string_lossy().into(),
                all: true,
                selected: Vec::new(),
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: ConflictPolicy::Ask,
                allow_high_ratio: false,
            },
            &Default::default()
        ),
        Err("unsupported_entry")
    ));
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
}

#[test]
#[ignore = "requires Rust worker and XDZIP_RAR26_FIXTURE, checks 2 GiB without output"]
fn rust_rar26_large_check_keeps_u64_counters_without_staging_content() {
    let path = PathBuf::from(
        std::env::var_os("XDZIP_RAR26_FIXTURE").expect("official2.90 large26 fixture"),
    );
    let archive = Archive::open(&path, &Default::default()).unwrap();
    assert_eq!(archive.rows[0].size, 2_147_483_649);
    let checked = check(&archive, false);
    assert_eq!(
        (
            checked.verified_files,
            checked.verified_bytes,
            checked.decoded_bytes
        ),
        (1, 2_147_483_649, 2_147_483_649)
    );
    assert_eq!(
        (
            checked.written_bytes,
            checked.committed_bytes,
            checked.committed_files
        ),
        (0, 0, 0)
    );
}

#[test]
#[ignore = "requires built isolated codec worker and 514 MiB temporary output"]
fn seven_zip_streaming_creation_and_rebuild_exceed_former_cache() {
    let f = Fixture::new();
    let size = 513 * 1024 * 1024u64;
    let input = std::fs::File::create(f.0.join("input/large-zero.bin")).unwrap();
    input.set_len(size).unwrap();
    drop(input);
    let result = f.create("large.7z", 0, false, false, false, 0);
    assert!(result.written_bytes > 512 * 1024 * 1024);
    assert_eq!(result.verified_files, 3);
    let path = f.0.join("output/large.7z");
    assert!(std::fs::metadata(&path).unwrap().len() > size);
    let archive = Archive::open(&path, &Default::default()).unwrap();
    let result = check(&archive, false);
    assert_eq!(result.verified_files, 3);
    assert!(result.verified_bytes >= size);
    // Add the same source at the root while retaining the nested copy.
    // Neither 513 MiB stream may have to fit in the worker's old cache.
    let options = updating::Options {
        inputs: vec![f.0.join("input/large-zero.bin").to_string_lossy().into()],
        directory: String::new(),
        conflict: ConflictPolicy::Ask,
    };
    let digest = || {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        std::io::copy(&mut std::fs::File::open(&path).unwrap(), &mut hash).unwrap();
        hash.finalize()
    };
    let before = digest();
    let control = Control::default();
    let mut requested = false;
    let mut cancelled = None;
    updating::run(
        archive
            .update_job(options.clone(), &Default::default())
            .unwrap(),
        2,
        &control,
        &mut |s| {
            if !requested && s.status == Status::Running && s.decoded_bytes >= 1024 * 1024 {
                requested = control.cancel();
            }
            if s.status.terminal() {
                cancelled = Some(s);
            }
        },
    );
    assert!(requested);
    let cancelled = cancelled.unwrap();
    assert_eq!(cancelled.status, Status::Cancelled);
    assert_eq!(cancelled.committed_files, 0);
    assert_eq!(cancelled.leftovers, 0);
    assert_eq!(digest(), before);
    let updated = task(false, |control, publish| {
        updating::run(
            archive.update_job(options, &Default::default()).unwrap(),
            3,
            control,
            publish,
        )
    });
    assert_eq!(updated.committed_files, 4);
    assert_eq!(updated.verified_bytes, result.verified_bytes + size);
    let rebuilt = Archive::open(&path, &Default::default()).unwrap();
    for name in ["large-zero.bin", "input/large-zero.bin"] {
        assert!(
            rebuilt
                .rows
                .iter()
                .any(|r| r.name_bytes() == name.as_bytes() && r.size == size)
        );
    }
    assert_eq!(
        check(&rebuilt, false).verified_bytes,
        updated.verified_bytes
    );
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn rar7_store_roundtrip_and_dictionary_admission_publish_no_failed_output() {
    let archive = Archive::open(&fixture("rar7-store-small.rar"), &Default::default()).unwrap();
    assert_eq!(archive.rows[0].method, 70);
    assert_eq!(
        known_contents(&archive)["sample.txt"],
        b"RAR newest algorithm verification sample"
    );
    check(&archive, false);
    let f = Fixture::new();
    let target = f.0.join("limited-output");
    std::fs::create_dir(&target).unwrap();
    match Archive::open(&fixture("rar7-dictionary-limit.rar"), &Default::default()) {
        Err(ScanError::Limit) => (),
        Ok(archive) => {
            let job = archive
                .extraction_job(
                    extraction::Options {
                        target: target.to_string_lossy().into(),
                        all: true,
                        selected: vec![],
                        directory: String::new(),
                        create_folder: false,
                        shell_layout: 0,
                        conflict: ConflictPolicy::Ask,
                        allow_high_ratio: true,
                    },
                    &Default::default(),
                )
                .unwrap();
            let mut result = None;
            extraction::run(job, 8, &Default::default(), &mut |snapshot| {
                if snapshot.status.terminal() {
                    result = Some(snapshot);
                }
            });
            let result = result.unwrap();
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.error, "resource_limit");
            assert_eq!((result.committed_bytes, result.committed_files), (0, 0));
        }
        Err(error) => panic!("unexpected RAR7 admission result: {error}"),
    }
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
}

fn readonly_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/cab-iso")
        .join(name)
}
fn readonly_options(archive: &Archive, target: &Path) -> extraction::Options {
    extraction::Options {
        target: target.to_string_lossy().into(),
        all: false,
        selected: archive
            .rows
            .iter()
            .filter(|entry| !entry.link && !entry.warning)
            .map(|entry| entry.id.get().to_string())
            .collect(),
        directory: String::new(),
        create_folder: false,
        shell_layout: 0,
        conflict: ConflictPolicy::Ask,
        allow_high_ratio: true,
    }
}
fn assert_readonly(archive: &Archive, f: &Fixture) {
    assert!(!archive.can_update());
    assert_ne!(archive.edit_restriction & 4, 0);
    assert!(matches!(
        archive.update_job(
            updating::Options {
                inputs: vec![f.0.join("input/first.txt").to_string_lossy().into()],
                directory: String::new(),
                conflict: ConflictPolicy::Ask
            },
            &Default::default()
        ),
        Err("unsupported_feature")
    ));
}
fn readonly_transfer(archive: &Archive, f: &Fixture, label: &str, name: &str, bytes: &[u8]) {
    let target = f.0.join(format!("extract-{label}"));
    std::fs::create_dir(&target).unwrap();
    let options = readonly_options(archive, &target);
    let job = archive
        .extraction_job(options, &Default::default())
        .unwrap();
    task(false, |control, publish| {
        extraction::run(job, 2, control, publish)
    });
    assert_eq!(std::fs::read(target.join(name)).unwrap(), bytes);
    let cache = f.0.join(format!("cache-{label}"));
    std::fs::create_dir(&cache).unwrap();
    let entry = archive
        .rows
        .iter()
        .find(|entry| entry.name_bytes() == name.as_bytes())
        .unwrap();
    let job = archive
        .open_entry_job(entry.id.get(), &cache, &Default::default())
        .unwrap();
    let result = task(false, |control, publish| {
        extraction::run(job, 3, control, publish)
    });
    assert_eq!(std::fs::read(&result.open_path).unwrap(), bytes);
    let options = readonly_options(archive, &cache);
    let manifest = archive
        .export_manifest(&options, &Default::default())
        .unwrap();
    assert!(manifest.iter().any(|entry| entry.name == name));
    let job = archive.export_job(options, &Default::default()).unwrap();
    let result = task(false, |control, publish| {
        extraction::run(job, 4, control, publish)
    });
    assert_eq!(
        std::fs::read(Path::new(&result.target).join(name)).unwrap(),
        bytes
    );
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn cabinet_store_mszip_lzx_quantum_tasks_and_trailing_signature_are_read_only() {
    let f = Fixture::new();
    for (name, count) in [
        ("named.cab", 3),
        ("normal_2files_1folder.cab", 2),
        ("mszip_lzx_qtm.cab", 3),
    ] {
        let archive = Archive::open(&readonly_fixture(name), &Default::default()).unwrap();
        assert_eq!(archive.format(), Format::Cab);
        assert_eq!(archive.len(), count);
        assert_readonly(&archive, &f);
        let contents = known_contents(&archive);
        assert_eq!(check(&archive, false).verified_files, count as u64);
        if name == "named.cab" {
            assert_eq!(contents["hello.txt"], b"xdzip read-only archive fixture\n");
            assert_eq!(
                contents["nested/中文.txt"],
                "Unicode payload: 中文\n".as_bytes()
            );
            assert_eq!(contents["empty.txt"], b"");
            readonly_transfer(&archive, &f, "cab", "hello.txt", &contents["hello.txt"]);
            let mut signed = std::fs::read(readonly_fixture(name)).unwrap();
            signed.extend_from_slice(b"post-cabinet signature data");
            let path = f.0.join("signed.data");
            std::fs::write(&path, signed).unwrap();
            let signed = Archive::open(&path, &Default::default()).unwrap();
            assert_eq!(known_contents(&signed), contents);
        }
    }
    assert_eq!(
        crate::formats::creation_format("new.iso"),
        Some(Format::Iso)
    );
    assert_eq!(
        crate::formats::creation_format("new.udf"),
        Some(Format::Udf)
    );
    assert_eq!(crate::formats::creation_format("new.cab"), None);
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn cabinet_checksum_failure_publishes_no_selected_output() {
    let f = Fixture::new();
    let mut bytes = std::fs::read(readonly_fixture("named.cab")).unwrap();
    let block = u32::from_le_bytes(bytes[36..40].try_into().unwrap()) as usize;
    bytes[block..block + 4].copy_from_slice(&0xdead_beefu32.to_le_bytes());
    let path = f.0.join("bad-checksum.cab");
    std::fs::write(&path, bytes).unwrap();
    let archive = Archive::open(&path, &Default::default()).unwrap();
    let hello = archive
        .rows
        .iter()
        .find(|entry| entry.name_bytes() == b"hello.txt")
        .unwrap();
    let target = f.0.join("bad-output");
    std::fs::create_dir(&target).unwrap();
    let mut options = readonly_options(&archive, &target);
    options.selected = vec![hello.id.get().to_string()];
    let job = archive
        .extraction_job(options, &Default::default())
        .unwrap();
    let mut terminal = None;
    extraction::run(job, 9, &Default::default(), &mut |snapshot| {
        if snapshot.status.terminal() {
            terminal = Some(snapshot);
        }
    });
    let terminal = terminal.unwrap();
    assert_eq!(terminal.status, Status::Failed);
    assert_eq!(terminal.error, "integrity_error");
    assert_eq!((terminal.committed_files, terminal.committed_bytes), (0, 0));
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn cabinet_arbitrary_volume_names_open_from_every_part_and_detect_later_changes() {
    let f = Fixture::new();
    let root = f.0.join("volumes");
    std::fs::create_dir(&root).unwrap();
    for part in 1..=5 {
        let original = format!("cabd_multi_basic_pt{part}.cab");
        let mut bytes = std::fs::read(readonly_fixture(&original)).unwrap();
        for index in 1..=5 {
            let before = format!("cabd_multi_basic_pt{index}.cab");
            let after = format!("piece_{index:014}.bin");
            assert_eq!(before.len(), after.len());
            for at in 0..=bytes.len() - before.len() {
                if bytes[at..at + before.len()] == *before.as_bytes() {
                    bytes[at..at + before.len()].copy_from_slice(after.as_bytes());
                }
            }
        }
        std::fs::write(root.join(format!("piece_{part:014}.bin")), bytes).unwrap();
    }
    let data = (1..=5)
        .map(|index| format!("This is the data from cabinet part {index}.\n"))
        .collect::<String>()
        .into_bytes();
    let expected = BTreeMap::from([
        ("test1.txt".into(), data[..76].to_vec()),
        ("test2.txt".into(), data[76..114].to_vec()),
        ("test3.txt".into(), data[114..].to_vec()),
    ]);
    for part in 1..=5 {
        let archive = Archive::open(
            &root.join(format!("piece_{part:014}.bin")),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(archive.format(), Format::Cab);
        assert!(archive.source.is_split());
        assert_eq!(known_contents(&archive), expected);
        assert_readonly(&archive, &f);
        if part == 3 {
            check(&archive, false);
            readonly_transfer(&archive, &f, "cab-split", "test3.txt", &data[114..]);
        }
    }
    let archive =
        Archive::open(&root.join("piece_00000000000003.bin"), &Default::default()).unwrap();
    let final_part = root.join("piece_00000000000005.bin");
    std::fs::remove_file(&final_part).unwrap();
    assert_eq!(archive.source.validate(), Err(ScanError::SourceChanged));
    assert!(matches!(
        Archive::open(&root.join("piece_00000000000003.bin"), &Default::default()),
        Err(ScanError::MissingVolume)
    ));
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn cabinet_logical_previous_opens_each_volume_and_rejects_false_origins() {
    let fixture = Fixture::new();
    let root = fixture.0.join("logical-previous");
    std::fs::create_dir(&root).unwrap();
    for part in 1..=4 {
        let name = format!("owned-part{part}.cab");
        std::fs::copy(readonly_fixture(&name), root.join(&name)).unwrap();
    }
    let mut value = 0x713a_91d5u32;
    let expected: Vec<_> = (0..196608)
        .map(|_| {
            value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (value >> 24) as u8
        })
        .collect();
    for part in 1..=4 {
        let archive = Archive::open(
            &root.join(format!("owned-part{part}.cab")),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(archive.format(), Format::Cab);
        assert_eq!(
            known_contents(&archive),
            BTreeMap::from([("payload.bin".into(), expected.clone())])
        );
        if part == 3 {
            check(&archive, false);
            readonly_transfer(
                &archive,
                &fixture,
                "logical-previous",
                "payload.bin",
                &expected,
            );
        }
    }
    let last = root.join("owned-part4.cab");
    let original = std::fs::read(&last).unwrap();
    let mut wrong_origin = original.clone();
    let old = b"owned-part1.cab";
    let positions: Vec<_> = wrong_origin
        .windows(old.len())
        .enumerate()
        .filter_map(|(index, bytes)| (bytes == old).then_some(index))
        .collect();
    assert_eq!(positions.len(), 1);
    wrong_origin[positions[0]..positions[0] + old.len()].copy_from_slice(b"owned-part2.cab");
    std::fs::write(&last, wrong_origin).unwrap();
    assert!(matches!(
        Archive::open(&root.join("owned-part1.cab"), &Default::default()),
        Err(ScanError::Invalid)
    ));
    std::fs::write(&last, original).unwrap();
    let archive = Archive::open(&root.join("owned-part3.cab"), &Default::default()).unwrap();
    std::fs::remove_file(&last).unwrap();
    assert_eq!(archive.source.validate(), Err(ScanError::SourceChanged));
    assert!(matches!(
        Archive::open(&root.join("owned-part3.cab"), &Default::default()),
        Err(ScanError::MissingVolume)
    ));
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn optical_images_preserve_names_readable_content_and_reject_link_output_and_udf_fallback() {
    use std::io::Read;
    let f = Fixture::new();
    for (name, format) in [
        ("iso9660", Format::Iso),
        ("joliet", Format::Iso),
        ("rock-ridge", Format::Iso),
        ("udf", Format::Udf),
        ("udf-regular", Format::Udf),
        ("hybrid", Format::Udf),
    ] {
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(
            std::fs::File::open(readonly_fixture(&format!("{name}.iso.gz"))).unwrap(),
        )
        .read_to_end(&mut bytes)
        .unwrap();
        let path = f.0.join(format!("{name}.wrong-extension"));
        std::fs::write(&path, &bytes).unwrap();
        let archive = Archive::open(&path, &Default::default()).unwrap();
        assert_eq!(archive.format(), format);
        assert_readonly(&archive, &f);
        let hello = if name == "iso9660" {
            "HELLO.TXT"
        } else {
            "hello.txt"
        };
        let nested = if name == "iso9660" {
            "NESTED/DATA.TXT"
        } else {
            "nested/data.txt"
        };
        assert!(
            archive
                .rows
                .iter()
                .any(|entry| entry.name_bytes() == nested.as_bytes())
        );
        if name != "iso9660" {
            assert!(
                archive
                    .rows
                    .iter()
                    .any(|entry| entry.name_bytes() == "中文.txt".as_bytes())
            );
        }
        if format == Format::Udf {
            assert!(
                archive
                    .rows
                    .iter()
                    .any(|entry| entry.name_bytes() == b"udf-only.txt")
            );
        }
        let links: Vec<_> = archive.rows.iter().filter(|entry| entry.link).collect();
        if links.is_empty() {
            check(&archive, false);
        } else {
            let mut result = None;
            checking::run(
                archive.check_job(&Default::default()).unwrap(),
                7,
                &Default::default(),
                &mut |snapshot| {
                    if snapshot.status.terminal() {
                        result = Some(snapshot);
                    }
                },
            );
            let result = result.unwrap();
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.error, "unsupported_feature");
            for link in links {
                assert!(matches!(
                    archive.open_entry_job(link.id.get(), &f.0, &Default::default()),
                    Err("unsupported_feature")
                ));
            }
        }
        readonly_transfer(
            &archive,
            &f,
            name,
            hello,
            b"xdzip read-only archive fixture\n",
        );
        assert_eq!(
            std::fs::read(f.0.join(format!("extract-{name}")).join(nested)).unwrap(),
            "Unicode payload: 中文\n".as_bytes()
        );
        if name == "hybrid" {
            // Destroy UDF anchors/descriptors while preserving the complete ISO tree.
            for sector in bytes.chunks_mut(2048).skip(256) {
                sector.fill(0);
            }
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(
                crate::formats::detect(
                    &mut std::io::Cursor::new(std::fs::read(&path).unwrap()),
                    &Default::default()
                ),
                Ok(Format::Udf)
            );
            assert!(Archive::open(&path, &Default::default()).is_err());
        }
    }
}

#[test]
#[ignore = "requires built isolated codec worker"]
fn iso_extent_above_four_gib_reads_host_sparse_source_without_large_allocations() {
    use std::io::{self, Read, Seek, SeekFrom};
    struct Sparse {
        image: Vec<u8>,
        payload: Vec<u8>,
        extent: u64,
        length: u64,
        position: u64,
        read_bytes: u64,
        high_read: u64,
    }
    impl Read for Sparse {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            let count = output
                .len()
                .min(self.length.saturating_sub(self.position) as usize);
            let output = &mut output[..count];
            output.fill(0);
            let end = self.position + count as u64;
            for (base, bytes) in [
                (0, self.image.as_slice()),
                (self.extent, self.payload.as_slice()),
            ] {
                let start = self.position.max(base);
                let stop = end.min(base + bytes.len() as u64);
                if stop > start {
                    output[(start - self.position) as usize..(stop - self.position) as usize]
                        .copy_from_slice(&bytes[(start - base) as usize..(stop - base) as usize]);
                }
            }
            self.read_bytes += count as u64;
            self.high_read = self.high_read.max(end);
            self.position = end;
            Ok(count)
        }
    }
    impl Seek for Sparse {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            let position = match from {
                SeekFrom::Start(at) => i128::from(at),
                SeekFrom::Current(at) => i128::from(self.position) + i128::from(at),
                SeekFrom::End(at) => i128::from(self.length) + i128::from(at),
            };
            self.position = u64::try_from(position).map_err(|_| io::ErrorKind::InvalidInput)?;
            Ok(self.position)
        }
    }
    impl xdzip_codec_api::ReadSource for Sparse {}
    struct Sink(Vec<u8>);
    impl DecodedSink for Sink {
        fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }
    fn both32(image: &mut [u8], at: usize, value: u32) {
        image[at..at + 4].copy_from_slice(&value.to_le_bytes());
        image[at + 4..at + 8].copy_from_slice(&value.to_be_bytes());
    }
    let mut image = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(readonly_fixture("iso9660.iso.gz")).unwrap())
        .read_to_end(&mut image)
        .unwrap();
    let descriptor = 16 * 2048;
    let root = u32::from_le_bytes(
        image[descriptor + 158..descriptor + 162]
            .try_into()
            .unwrap(),
    ) as usize
        * 2048;
    let lba = 0x20_0008u32;
    both32(&mut image, descriptor + 80, lba + 1);
    let mut at = root;
    let mut changed = false;
    while image[at] != 0 {
        let size = image[at] as usize;
        let name_len = image[at + 32] as usize;
        if &image[at + 33..at + 33 + name_len] == b"HELLO.TXT;1" {
            both32(&mut image, at + 2, lba);
            changed = true;
        }
        at += size;
    }
    assert!(changed);
    let expected = b"xdzip read-only archive fixture\n";
    let mut source = Sparse {
        image,
        payload: expected.to_vec(),
        extent: u64::from(lba) * 2048,
        length: u64::from(lba + 1) * 2048,
        position: 0,
        read_bytes: 0,
        high_read: 0,
    };
    let control = Cancellation::default();
    let codec = crate::formats::codec(Format::Iso);
    let rows = codec
        .scan(&mut source, &control, Default::default())
        .unwrap();
    let hello = rows
        .iter()
        .find(|entry| entry.name_bytes() == b"HELLO.TXT")
        .unwrap();
    let mut sink = Sink(Vec::new());
    codec
        .open_payload(&mut source, &rows, &control)
        .unwrap()
        .decode(hello, &mut sink, &control)
        .unwrap();
    assert_eq!(sink.0, expected);
    assert!(source.high_read > 4 * 1024 * 1024 * 1024);
    assert!(source.read_bytes < 2 * 1024 * 1024);
}

fn two_image_wim(files: usize) -> Vec<u8> {
    image_set(files, 2)
}
fn image_set(files: usize, count: usize) -> Vec<u8> {
    use sha1::{Digest, Sha1};
    let mut image = vec![0u8; 208];
    image[..8].copy_from_slice(b"MSWIM\0\0\0");
    image[8] = 208;
    image[13] = 13;
    image[14] = 1;
    image[40] = 1;
    image[42] = 1;
    image[44] = count as u8;
    let mut table = vec![];
    for (tag, payload) in [("A", b"one"), ("B", b"two")].into_iter().take(count) {
        let mut meta = vec![0; 120 + 120 * files + 8];
        meta[0] = 8;
        meta[8] = 104;
        meta[16] = 16;
        meta[24] = 120;
        for (i, row) in meta[120..].as_chunks_mut::<120>().0.iter_mut().enumerate() {
            row[0] = 120;
            row[8] = 32;
            row[100] = 14;
            for (j, c) in format!("{tag}{i:06}").bytes().enumerate() {
                row[102 + 2 * j] = c;
            }
        }
        let index = if count == 1 { files - 1 } else { 0 };
        meta[184 + 120 * index..204 + 120 * index].copy_from_slice(&Sha1::digest(payload));
        table.extend((meta.len() as u64 | 2 << 56).to_le_bytes());
        table.extend((image.len() as u64).to_le_bytes());
        table.extend((meta.len() as u64).to_le_bytes());
        table.extend([1, 0, 1, 0, 0, 0]);
        table.extend(Sha1::digest(&meta));
        image.extend(meta);
    }
    for bytes in [b"one", b"two"] {
        table.extend(3u64.to_le_bytes());
        table.extend((image.len() as u64).to_le_bytes());
        table.extend(3u64.to_le_bytes());
        table.extend([1, 0, 1, 0, 0, 0]);
        table.extend(Sha1::digest(bytes));
        image.extend(bytes);
    }
    let at = image.len() as u64;
    image[48] = table.len() as u8;
    image[55] = 2;
    image[56..64].copy_from_slice(&at.to_le_bytes());
    image[64] = table.len() as u8;
    image.extend(table);
    image
}

#[test]
#[ignore = "requires isolated worker, optionally XDZIP_TEST_GHO with FAT and NTFS partitions"]
fn disk_interactive_preserves_partition_and_directory_ids() {
    use crate::service::Command;
    use xdzip_codec_api::ScanError;
    let fixture = Fixture::new();
    let path = fixture.0.join("nested.vhd");
    let mut data = vec![0; 512 * 16];
    data[11..13].copy_from_slice(&512u16.to_le_bytes());
    data[13] = 1;
    data[14] = 1;
    data[16] = 1;
    data[17] = 16;
    data[19] = 16;
    data[21] = 248;
    data[22] = 1;
    data[54..62].copy_from_slice(b"FAT12   ");
    data[510..518].copy_from_slice(&[85, 170, 248, 255, 255, 255, 255, 255]);
    data[1024..1035].copy_from_slice(b"FOLDER     ");
    data[1035] = 16;
    data[1050] = 2;
    data[1536..1547].copy_from_slice(b"FILE    TXT");
    data[1562] = 3;
    data[1564] = 6;
    data[2048..2054].copy_from_slice(b"sample");
    let mut footer = [0u8; 512];
    footer[..8].copy_from_slice(b"conectix");
    footer[11] = 2;
    footer[13] = 1;
    footer[16..24].fill(255);
    footer[48..56].copy_from_slice(&(data.len() as u64).to_be_bytes());
    footer[63] = 2;
    let sum = !footer.iter().map(|&v| v as u32).sum::<u32>();
    footer[64..68].copy_from_slice(&sum.to_be_bytes());
    data.extend(footer);
    std::fs::write(&path, data).unwrap();
    let control = Cancellation::default();
    let open = |path: &Path| {
        Archive::scan_source(
            path,
            &control,
            None,
            crate::ScanMode::Interactive,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let browse = |directory: &str| Command::Browse {
        session: 1,
        directory: directory.into(),
        text: String::new(),
        query: 0,
        generation: 0,
        revision: 0,
        offset: 0,
        sort: 0,
        focus_entry: 0,
        remember: vec![],
    };
    let mut tree = open(&path);
    assert_eq!(tree.len(), 1);
    assert!(tree.prepare_wim(&browse("d1"), &control).unwrap());
    assert_eq!(tree.len(), 2);
    let prefix = tree.rows.clone();
    assert!(tree.prepare_wim(&browse("d2"), &control).unwrap());
    assert!(tree.rows.starts_with(&prefix));
    assert_eq!(tree.len(), 3);
    assert!(
        known_contents(&tree)
            .values()
            .any(|bytes| bytes == b"sample")
    );
    {
        struct Collected(Vec<u8>);
        impl xdzip_codec_api::payload::DecodedSink for Collected {
            fn write_chunk(
                &mut self,
                bytes: &[u8],
            ) -> Result<(), xdzip_codec_api::payload::DecodeError> {
                self.0.extend_from_slice(bytes);
                Ok(())
            }
        }
        let mut source = tree.source.fork().unwrap();
        let mut reader = crate::formats::codec(tree.format)
            .open_payload(&mut source, &tree.rows, &control)
            .unwrap();
        let mut collected = Collected(Vec::new());
        for _ in 0..2 {
            reader
                .decode(&tree.rows[2], &mut collected, &control)
                .unwrap();
        }
        assert_eq!(collected.0, b"samplesample");
    }
    // The page locator must not allow even the first payload byte out if
    // the worker disagrees with either the row or the page cardinality.
    for wrong_count in [false, true] {
        struct RejectOutput;
        impl xdzip_codec_api::payload::DecodedSink for RejectOutput {
            fn write_chunk(
                &mut self,
                _: &[u8],
            ) -> Result<(), xdzip_codec_api::payload::DecodeError> {
                panic!("stale record exposed payload")
            }
        }
        let mut source = tree.source.fork().unwrap();
        let mut stale = tree.rows[2].clone();
        if wrong_count {
            source.wim_pages.last_mut().unwrap().count += 1;
        } else {
            stale.raw_name[0] ^= 1;
        }
        let mut reader = crate::formats::codec(tree.format)
            .open_payload(&mut source, &tree.rows, &control)
            .unwrap();
        assert!(reader.decode(&stale, &mut RejectOutput, &control).is_err());
    }
    if let Some(path) = std::env::var_os("XDZIP_TEST_GHO") {
        // Private fixture only. Never pass a password in the command line or print it.
        let mut tree = if let Some(secret_path) = std::env::var_os("XDZIP_TEST_GHO_PASSWORD_FILE") {
            let scan = |password| {
                Archive::scan_source(
                    Path::new(&path),
                    &control,
                    password,
                    crate::ScanMode::Interactive,
                    None,
                    None,
                    None,
                )
            };
            assert!(matches!(scan(None), Err(ScanError::PasswordRequired)));
            let wrong = extraction::Password::new("wrong-fixture-password".into()).unwrap();
            assert!(matches!(scan(Some(wrong)), Err(ScanError::WrongPassword)));
            let secret = std::fs::read_to_string(secret_path).unwrap();
            let password = extraction::Password::new(secret.trim_end().into()).unwrap();
            let archive = scan(Some(password)).unwrap();
            assert!(archive.rows.iter().all(|entry| entry.encrypted));
            archive
        } else {
            open(Path::new(&path))
        };
        assert_eq!(tree.len(), 2);
        for id in ["d1", "d2"] {
            assert!(tree.prepare_wim(&browse(id), &control).unwrap());
            assert!(!known_contents(&tree).is_empty());
        }
    }
    if let Some(path) = std::env::var_os("XDZIP_TEST_LARGE_GHO") {
        let path = PathBuf::from(path);
        let password = std::env::var_os("XDZIP_TEST_LARGE_GHO_PASSWORD_FILE").map(|file| {
            assert!(matches!(
                Archive::open(&path, &control),
                Err(ScanError::PasswordRequired)
            ));
            let secret = std::fs::read_to_string(file).unwrap();
            extraction::Password::new(secret.trim_end().into()).unwrap()
        });
        let archive = Archive::open_with_password(&path, &control, password).unwrap();
        assert_eq!(archive.format, xdzip_codec_api::Format::Gho);
        assert!(!archive.source.is_split());
        let result = check(&archive, false);
        assert!(result.verified_bytes > 1u64 << 32);
        assert_eq!(result.verified_bytes, result.decoded_bytes);
        assert_eq!(result.verified_bytes, result.declared_bytes);
        assert_eq!(result.skipped_files, 0);
        archive.source.validate().unwrap();
    }
}

#[test]
#[ignore = "requires isolated worker, optionally an independent two-image XDZIP_TEST_WIM"]
fn wim_interactive_session_expands_only_requested_images() {
    use crate::service::Command;
    let fixture = Fixture::new();
    let path = std::env::var_os("XDZIP_TEST_WIM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let path = fixture.0.join("small.wim");
            std::fs::write(&path, two_image_wim(2)).unwrap();
            path
        });
    let control = Cancellation::default();
    let open = |path: &Path| {
        Archive::scan_source(
            path,
            &control,
            None,
            crate::ScanMode::Interactive,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let mut archive = open(&path);
    assert_eq!(archive.len(), 2);
    let browse = |directory: &str| Command::Browse {
        session: 1,
        directory: directory.into(),
        text: String::new(),
        query: 0,
        generation: 0,
        revision: 0,
        offset: 0,
        sort: 0,
        focus_entry: 0,
        remember: vec![],
    };
    // The first level includes the directory but not its nested payload.
    let nested = fixture.0.join("nested.wim");
    let mut bytes = image_set(2, 1);
    let table = u64::from_le_bytes(bytes[56..64].try_into().unwrap()) as usize;
    let meta = &mut bytes[208..table - 6];
    meta[128] = 16;
    meta[136..144].copy_from_slice(&248u64.to_le_bytes());
    meta[184..204].fill(0);
    meta.copy_within(240..360, 248);
    meta[240..248].fill(0);
    // Move the lookup table and payload after the extra terminator.
    bytes.splice(table - 6..table - 6, [0; 8]);
    let table = table + 8;
    bytes[56..64].copy_from_slice(&(table as u64).to_le_bytes());
    bytes[table..table + 8].copy_from_slice(&(376u64 | 2 << 56).to_le_bytes());
    bytes[table + 16..table + 24].copy_from_slice(&376u64.to_le_bytes());
    for i in 0..2 {
        let pos = table + 58 + 50 * i;
        bytes[pos..pos + 8].copy_from_slice(&((table - 6 + 3 * i) as u64).to_le_bytes());
    }
    use sha1::{Digest, Sha1};
    let hash = Sha1::digest(&bytes[208..table - 6]);
    bytes[table + 30..table + 50].copy_from_slice(&hash);
    std::fs::write(&nested, bytes).unwrap();
    let mut tree = open(&nested);
    assert_eq!(tree.len(), 1);
    assert!(tree.prepare_wim(&browse("d1"), &control).unwrap());
    assert_eq!(tree.len(), 2);
    let prefix = tree.rows.clone();
    assert!(tree.prepare_wim(&browse("d2"), &control).unwrap());
    assert!(tree.rows.starts_with(&prefix));
    assert_eq!(tree.len(), 3);
    assert_eq!(tree.rows[2].display_name, "1/A000000/A000001");
    assert!(archive.prepare_wim(&browse("d2"), &control).unwrap());
    assert_eq!(archive.len(), 4);
    assert!(!archive.prepare_wim(&browse("2"), &control).unwrap());
    let contents = known_contents(&archive);
    assert!(contents.keys().all(|name| name.starts_with('2')));
    assert!(contents.values().any(|data| data == b"two"));
    let before = archive.rows.clone();
    assert!(
        archive
            .prepare_wim_selection(&["d1".into()], &control)
            .unwrap()
    );
    assert_eq!(archive.len(), 6);
    assert!(
        !archive
            .prepare_wim(&Command::Check { session: 1 }, &control)
            .unwrap()
    );
    assert!(archive.rows.starts_with(&before));
    assert_eq!(
        known_contents(&archive),
        known_contents(&Archive::open(&path, &control).unwrap())
    );
    let mut data = std::fs::read(&path).unwrap();
    let table = u64::from_le_bytes(data[56..64].try_into().unwrap()) as usize;
    let pos = u64::from_le_bytes(data[table + 8..table + 16].try_into().unwrap()) as usize;
    data[pos + 10] ^= 1;
    let dir = Fixture::new();
    let file = dir.0.join("bad.wim");
    std::fs::write(&file, data).unwrap();
    let mut archive = open(&file);
    assert!(archive.prepare_wim(&browse("2"), &control).unwrap());
    assert!(archive.prepare_wim(&browse("d1"), &control).is_err());
    assert_eq!(known_contents(&archive), contents);
    let target = dir.0.join("healthy");
    std::fs::create_dir(&target).unwrap();
    let mut options = readonly_options(&archive, &target);
    options.selected = vec!["2".into()];
    let job = archive.extraction_job(options, &control).unwrap();
    task(false, |control, publish| {
        extraction::run(job, 2, control, publish)
    });
    for (name, bytes) in contents {
        assert_eq!(std::fs::read(target.join(name)).unwrap(), bytes);
    }
    assert!(Archive::open(&file, &control).is_err());
}

#[test]
#[ignore = "requires isolated worker, exercises two 125000-file WIM trees via desktop service"]
fn wim_interactive_large_images_have_independent_budgets() {
    use crate::service::{self, Command, Payload};
    // Each tree crosses the worker page size, and together they exceed the legacy catalog limit.
    let image = two_image_wim(125000);
    let root = Fixture::new();
    let path = root.0.join("large.wim");
    std::fs::write(&path, image).unwrap();
    let (client, mut receiver) = service::start().unwrap();
    let mut page = |command| {
        let id = client.submit_wait(command).unwrap();
        let event = receiver.receive().unwrap();
        assert_eq!(event.request, id);
        let Payload::Page {
            session,
            archive_total,
            total,
            rows,
            ..
        } = event.payload
        else {
            panic!("unexpected response {:?}", event.payload);
        };
        assert!(matches!(
            receiver.receive().unwrap().payload,
            Payload::Finished("")
        ));
        (session, archive_total, total, rows[0].name.clone())
    };
    let (session, all, total, _) = page(Command::Open(path.to_string_lossy().into_owned()));
    assert_eq!((all, total), (2, 2));
    let browse = |session, directory: &str| Command::Browse {
        session,
        directory: directory.into(),
        text: String::new(),
        query: 0,
        generation: 0,
        revision: 0,
        offset: 0,
        sort: 0,
        focus_entry: 0,
        remember: vec![],
    };
    let (first, all, n, name) = page(browse(session, "d2"));
    assert_eq!((all, n), (125002, 125000));
    assert!(name.starts_with("2/B"));
    let (second, all, n, name) = page(browse(first, "1"));
    assert_ne!(first, second);
    assert_eq!((all, n), (125002, 125000));
    assert!(name.starts_with("1/A"));
    // An abandoned page must not invalidate the preceding session.
    let (restored, _, _, name) = page(browse(first, "2"));
    assert_eq!(restored, first);
    assert!(name.starts_with("2/B"));
    let mut search = browse(first, "");
    if let Command::Browse { text, .. } = &mut search {
        *text = "124999".into();
    }
    let (_, all, n, _) = page(search);
    assert_eq!((all, n), (250002, 2));
    drop(client);
    drop(receiver);
    let single = root.0.join("single.wim");
    std::fs::write(&single, image_set(250001, 1)).unwrap();
    let ctrl = Cancellation::default();
    let archive = Archive::open(&single, &ctrl).unwrap();
    assert!(archive.disk.is_some());
    assert_eq!(archive.len(), 250002);
    let target = root.0.join("selected");
    std::fs::create_dir(&target).unwrap();
    let mut options = readonly_options(&archive, &target);
    options.selected = vec!["250002".into()];
    let job = archive.extraction_job(options, &ctrl).unwrap();
    task(false, |control, publish| {
        extraction::run(job, 2, control, publish)
    });
    assert_eq!(std::fs::read(target.join("1/A250000")).unwrap(), b"one");
    let verified = check(&archive, false);
    assert_eq!(verified.verified_files, 250001);
    assert_eq!(verified.verified_bytes, 3);
}
