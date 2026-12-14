use super::*;
use std::io::Cursor;
use xdzip_codec_api::{
    Cancellation, MetadataCodec, ScanLimits,
    payload::{DecodeError, DecodedSink, PayloadCodec},
};
use xdzip_compression::{DeflateWriter, crc32};

const END_SIG: [u8; 4] = [0x22, 0x82, 0xe2, 0x08];
const FILE_SIG: [u8; 4] = [0xe3, 0x90, 0x85, 0x0a];
const FILENAME_SIG: [u8; 4] = [0xac, 0x91, 0x85, 0x0a];
const BLOCK_SIG: [u8; 4] = [0x13, 0x0c, 0xb5, 0x02];

#[test]
fn solid_stream_ranges_share_packed_data_and_validate_every_crc() {
    let cancel = Cancellation::default();
    let alpha = b"Alpha solid data\n".repeat(97);
    let omega = (0..241).collect::<Vec<_>>().repeat(7);
    for data in [
        include_bytes!("../../../tests/fixtures/egg/solid/store.egg").as_slice(),
        include_bytes!("../../../tests/fixtures/egg/solid/deflate.egg").as_slice(),
        include_bytes!("../../../tests/fixtures/egg/solid/bzip2.egg").as_slice(),
        include_bytes!("../../../tests/fixtures/egg/solid/bzip2-members.egg").as_slice(),
        include_bytes!("../../../tests/fixtures/egg/solid/lzma.egg").as_slice(),
    ] {
        let mut input = Cursor::new(data);
        let rows = EggCodec
            .scan(&mut input, &cancel, ScanLimits::default())
            .unwrap();
        assert!(rows[0].directory && !rows[2].directory);
        assert!(
            rows[1..]
                .iter()
                .all(|row| row.payload_supported() && !row.packed_size_known())
        );
        let mut reader = EggCodec.open_payload(&mut input, &rows, &cancel).unwrap();
        for (at, expected) in [(3, omega.as_slice()), (1, alpha.as_slice()), (2, &[][..])] {
            let mut sink = Sink(Vec::new());
            reader.decode(&rows[at], &mut sink, &cancel).unwrap();
            assert_eq!(sink.0, expected);
        }
    }

    let mut damaged = include_bytes!("../../../tests/fixtures/egg/solid/deflate.egg").to_vec();
    let index = inspect(&mut Cursor::new(&damaged), &cancel, ScanLimits::default()).unwrap();
    let last = index.solid.unwrap().blocks.pop().unwrap();
    damaged[last.offset as usize - 8] ^= 1;
    let mut input = Cursor::new(damaged);
    let mut reader = Reader::fresh(&mut input, &cancel).unwrap();
    let mut sink = Sink(Vec::new());
    assert_eq!(
        reader.decode(1, &mut sink, &cancel),
        Err(DecodeError::Integrity)
    );
    assert!(sink.0.is_empty());
}

#[test]
fn encrypted_solid_authenticates_all_portions_for_each_selected_file() {
    let cancel = Cancellation::default();
    let limits = ScanLimits::default();
    let password = "fixture-password";
    let expected = b"Alpha solid data\n".repeat(97);
    for (bytes, label) in [
        (
            include_bytes!("../../../tests/fixtures/egg/solid/encrypted-zipcrypto.egg").as_slice(),
            "ZipCrypto",
        ),
        (
            include_bytes!("../../../tests/fixtures/egg/solid/encrypted-aes128.egg").as_slice(),
            "AES-128",
        ),
        (
            include_bytes!("../../../tests/fixtures/egg/solid/encrypted-aes256.egg").as_slice(),
            "AES-256",
        ),
        (
            include_bytes!("../../../tests/fixtures/egg/solid/encrypted-lea128.egg").as_slice(),
            "LEA-128",
        ),
        (
            include_bytes!("../../../tests/fixtures/egg/solid/encrypted-lea256.egg").as_slice(),
            "LEA-256",
        ),
        (
            include_bytes!("../../../tests/fixtures/egg/solid/encrypted-mixed.egg").as_slice(),
            "Mixed EGG encryption",
        ),
    ] {
        let mut source = Cursor::new(bytes);
        let rows = EggCodec.scan(&mut source, &cancel, limits).unwrap();
        assert!(
            rows[1..]
                .iter()
                .all(|row| row.encrypted && row.password_supported)
        );
        assert_eq!(rows[1].details.encryption.as_deref(), Some(label));
        let mut reader = EggCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        assert_eq!(
            reader.decode(&rows[1], &mut sink, &cancel),
            Err(DecodeError::PasswordRequired)
        );
        reader
            .decode_with_password(&rows[1], &mut sink, &cancel, Some(password))
            .unwrap();
        assert_eq!(sink.0, expected);
        // A previously successful decode does not bypass password admission.
        assert_eq!(
            reader.decode(&rows[1], &mut Sink(Vec::new()), &cancel),
            Err(DecodeError::PasswordRequired)
        );
    }

    let mut damaged =
        include_bytes!("../../../tests/fixtures/egg/solid/encrypted-mixed.egg").to_vec();
    let header = damaged
        .windows(4)
        .rposition(|part| part == [0x0f, 0x47, 0xd1, 0x08])
        .unwrap();
    let length = usize::from(u16::from_le_bytes([
        damaged[header + 5],
        damaged[header + 6],
    ]));
    damaged[header + 7 + length - 1] ^= 1;
    let mut source = Cursor::new(damaged);
    let mut reader = Reader::fresh(&mut source, &cancel).unwrap();
    assert_eq!(
        reader.decode_with_password(1, &mut Sink(Vec::new()), &cancel, Some(password)),
        Err(DecodeError::Integrity)
    );
}

#[test]
fn filename_declarations_and_parent_ids_resolve_before_extraction() {
    use xdzip_codec_api::names::NameEncoding;

    let fixture = include_bytes!("../../../tests/fixtures/egg/filenames.egg");
    let cancel = Cancellation::default();
    let scan = |bytes: &[u8]| {
        EggCodec
            .scan(&mut Cursor::new(bytes), &cancel, ScanLimits::default())
            .unwrap()
    };
    let rows = scan(fixture);
    assert_eq!(rows[0].name_bytes(), "folder/表.txt".as_bytes());
    assert_eq!(rows[0].name_encoding, NameEncoding::Legacy("Shift_JIS"));
    assert_eq!(rows[0].raw_name, b"\x95\x5c.txt");
    assert_eq!(rows[1].name_bytes(), "뷁.txt".as_bytes());
    assert_eq!(rows[1].name_encoding, NameEncoding::Legacy("EUC-KR"));
    assert_eq!(rows[2].name_bytes(), "中文.txt".as_bytes());
    assert_eq!(rows[2].name_encoding, NameEncoding::Utf8);
    assert_eq!(rows[3].name_bytes(), b"folder/");
    assert!(rows.iter().all(|row| row.payload_supported()));

    let filename_at: Vec<_> = fixture
        .windows(4)
        .enumerate()
        .filter_map(|(at, part)| (part == FILENAME_SIG).then_some(at))
        .collect();
    let first = filename_at[0];
    for (offset, value) in [
        (first + 7, 0xff), // Unsupported code page.
        (first + 9, 78),   // Missing parent.
        (first + 9, 34),   // Parent is a regular file.
        (first + 9, 12),   // Self reference.
    ] {
        let mut changed = *fixture;
        changed[offset] = value;
        let rows = scan(&changed);
        assert_eq!(rows[0].name_encoding, NameEncoding::Unresolved);
        assert!(!rows[0].payload_supported());
        assert!(rows[1..].iter().all(|row| row.payload_supported()));
    }
    let mut changed = *fixture;
    changed[filename_at[2] + 7] = 0xff;
    let rows = scan(&changed);
    assert_eq!(rows[2].name_encoding, NameEncoding::Unresolved);
    assert!(!rows[2].payload_supported());

    let mut changed = *fixture;
    changed[filename_at[1] - 12..filename_at[1] - 8].copy_from_slice(&77u32.to_le_bytes());
    let rows = scan(&changed);
    assert!(!rows[0].payload_supported());
}

#[test]
fn mixed_blocks_validate_crc_layout_and_the_complete_lea_ciphertext() {
    let fixture = include_bytes!("../../../tests/fixtures/egg/multiblock.egg");
    let cancel = Cancellation::default();
    let limits = ScanLimits::default();
    let index = inspect(&mut Cursor::new(fixture), &cancel, limits).unwrap();
    let rows = EggCodec
        .scan(&mut Cursor::new(fixture), &cancel, limits)
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert!(row.payload_supported());
        assert_eq!(row.method, xdzip_codec_api::EGG_MIXED_METHOD);
        assert_eq!(row.details.crc, None);
    }
    let expected: Vec<_> = (0..251)
        .chain(b"raw deflate block\0".repeat(37))
        .chain(b"BZip2 block\r\n".repeat(51))
        .chain(b"LZMA block\xff".repeat(72))
        .chain(b"AB\xe8\x17\0\0\0tail".iter().copied())
        .chain(std::iter::repeat_n(b'Q', 576))
        .collect();
    let decode = |bytes: &[u8], at: usize, password| {
        let rows = EggCodec
            .scan(&mut Cursor::new(bytes), &cancel, limits)
            .unwrap();
        let mut source = Cursor::new(bytes);
        let mut reader = EggCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        reader.decode_with_password(&rows[at], &mut sink, &cancel, password)?;
        Ok(sink.0)
    };
    assert_eq!(decode(fixture, 0, None).unwrap(), expected);
    assert_eq!(
        decode(fixture, 1, Some("fixture-password")).unwrap(),
        expected
    );
    assert_eq!(
        decode(fixture, 1, Some("incorrect")),
        Err(DecodeError::WrongPassword)
    );

    let mut damaged = *fixture;
    damaged[index.records[1].payload_offset as usize - 27] ^= 1;
    assert_eq!(
        decode(&damaged, 1, Some("fixture-password")),
        Err(DecodeError::Integrity)
    );

    let last = &index.records[0].blocks[4];
    assert_eq!(last.method, 3);
    for relative in [2 + 8, last.packed_size as usize - 1] {
        damaged = *fixture;
        damaged[last.offset as usize + relative] ^= 1;
        assert_eq!(decode(&damaged, 0, None), Err(DecodeError::Integrity));
    }
    damaged = *fixture;
    damaged[last.offset as usize - 8] ^= 1;
    assert_eq!(decode(&damaged, 0, None), Err(DecodeError::Integrity));
    assert!(matches!(
        EggCodec.open_payload(&mut Cursor::new(damaged), &rows, &cancel),
        Err(DecodeError::Integrity)
    ));

    damaged = *fixture;
    damaged[last.offset as usize - 18] = 50;
    let unsupported = EggCodec
        .scan(&mut Cursor::new(damaged), &cancel, limits)
        .unwrap();
    assert!(!unsupported[0].payload_supported() && unsupported[1].payload_supported());
    assert_eq!(
        unsupported[0].details.rejection,
        Some(xdzip_codec_api::EntryRejection::Method)
    );

    damaged = *fixture;
    damaged[index.records[0].header_offset as usize + 8] ^= 1;
    assert_eq!(
        inspect(&mut Cursor::new(damaged), &cancel, limits),
        Err(xdzip_codec_api::ScanError::Invalid)
    );
}

#[test]
fn lea_reference_members_validate_ciphertext_and_output_under_each_compression_method() {
    let fixture = include_bytes!("../../../tests/fixtures/egg/lea.egg");
    let cancel = Cancellation::default();
    let mut source = Cursor::new(fixture);
    let rows = EggCodec
        .scan(&mut source, &cancel, ScanLimits::default())
        .unwrap();
    let index = inspect(&mut source, &cancel, ScanLimits::default()).unwrap();
    let mut reader = EggCodec.open_payload(&mut source, &rows, &cancel).unwrap();
    assert_eq!(rows.len(), 8);
    for (at, row) in rows.iter().enumerate() {
        assert!(row.encrypted && row.payload_supported());
        assert_eq!(row.method, [0, 1, 2, 4][at % 4]);
        assert_eq!(
            row.details.encryption.as_deref(),
            Some(["LEA-128", "LEA-256"][at / 4])
        );
        let mut sink = Sink(Vec::new());
        assert_eq!(
            reader.decode(row, &mut sink, &cancel),
            Err(DecodeError::PasswordRequired)
        );
        assert_eq!(
            reader.decode_with_password(row, &mut sink, &cancel, Some("wrong-password")),
            Err(DecodeError::WrongPassword)
        );
        assert!(sink.0.is_empty());
        reader
            .decode_with_password(row, &mut sink, &cancel, Some("fixture-password"))
            .unwrap();
        assert_eq!(sink.0, b"EGG LEA interoperability input.\n".repeat(64));

        let mut damaged = *fixture;
        damaged[index.records[at].payload_offset as usize - 27] ^= 1;
        let mut invalid = Cursor::new(damaged);
        let mut reader = EggCodec.open_payload(&mut invalid, &rows, &cancel).unwrap();
        assert_eq!(
            reader.decode_with_password(
                row,
                &mut Sink(Vec::new()),
                &cancel,
                Some("fixture-password")
            ),
            Err(DecodeError::Integrity)
        );
    }
}

#[test]
fn reference_bzip2_and_lzma_members_match_their_original_contents() {
    for (method, bytes) in [
        (
            2,
            include_bytes!("../../../tests/fixtures/egg/bzip2.egg").as_slice(),
        ),
        (
            4,
            include_bytes!("../../../tests/fixtures/egg/lzma.egg").as_slice(),
        ),
    ] {
        let mut source = Cursor::new(bytes);
        let cancel = Cancellation::default();
        let entries = EggCodec
            .scan(&mut source, &cancel, ScanLimits::default())
            .unwrap();
        assert_eq!(entries[0].method, method);
        assert!(entries[0].payload_supported());
        let mut reader = EggCodec
            .open_payload(&mut source, &entries, &cancel)
            .unwrap();
        let mut result = Sink(Vec::new());
        reader.decode(&entries[0], &mut result, &cancel).unwrap();
        assert_eq!(result.0, b"EGG compression method audit\n".repeat(128));
    }
}

#[test]
fn reference_aes_bzip2_and_lzma_require_the_correct_password_and_authenticate() {
    let bytes = include_bytes!("../../../tests/fixtures/egg/aes-compressed.egg");
    let control = Cancellation::default();
    let mut source = Cursor::new(bytes);
    let rows = EggCodec
        .scan(&mut source, &control, ScanLimits::default())
        .unwrap();
    let mut reader = EggCodec.open_payload(&mut source, &rows, &control).unwrap();
    assert_eq!(
        rows.iter().map(|row| row.method).collect::<Vec<_>>(),
        [2, 4]
    );
    for row in &rows {
        let mut sink = Sink(Vec::new());
        assert!(row.encrypted && row.payload_supported());
        assert_eq!(
            reader.decode(row, &mut sink, &control),
            Err(DecodeError::PasswordRequired)
        );
        assert_eq!(
            reader.decode_with_password(row, &mut sink, &control, Some("wrong-password")),
            Err(DecodeError::WrongPassword)
        );
        assert!(sink.0.is_empty());
        reader
            .decode_with_password(row, &mut sink, &control, Some("fixture-password"))
            .unwrap();
        assert_eq!(sink.0, b"EGG compression method audit\n".repeat(128));
    }
}

#[test]
fn reference_zipcrypto_and_aes_entries_verify_before_success() {
    let fixture = include_bytes!("../../../tests/fixtures/egg/zipcrypto-aes.egg");
    let cancel = Cancellation::default();
    let rows = EggCodec
        .scan(&mut Cursor::new(fixture), &cancel, ScanLimits::default())
        .unwrap();
    let index = inspect(&mut Cursor::new(fixture), &cancel, ScanLimits::default()).unwrap();
    let decode = |bytes: &[u8], at, password| {
        let mut source = Cursor::new(bytes);
        let mut reader = EggCodec.open_payload(&mut source, &rows, &cancel).unwrap();
        let mut sink = Sink(Vec::new());
        reader.decode_with_password(&rows[at], &mut sink, &cancel, password)?;
        Ok(sink.0)
    };
    assert_eq!(rows.len(), 6);
    for (at, row) in rows.iter().enumerate() {
        assert!(row.encrypted && row.payload_supported());
        assert_eq!(row.method, (at % 2) as u16);
        assert_eq!(
            row.details.encryption.as_deref(),
            Some(["ZipCrypto", "AES-128", "AES-256"][at / 2])
        );
        assert_eq!(
            decode(fixture, at, None),
            Err(DecodeError::PasswordRequired)
        );
        assert!(matches!(
            decode(fixture, at, Some("incorrect")),
            Err(DecodeError::WrongPassword
                | DecodeError::PasswordOrIntegrity
                | DecodeError::Integrity)
        ));
        assert_eq!(
            decode(fixture, at, Some("fixture-password")).unwrap(),
            b"EGG encryption fixture.".repeat(64)
        );
        if at >= 2 {
            let mut damaged = *fixture;
            // The authentication tag is the last field before the file's end
            // marker and the 22-byte block header.
            damaged[index.records[at].payload_offset as usize - 27] ^= 1;
            assert_eq!(
                decode(&damaged, at, Some("fixture-password")),
                Err(DecodeError::Integrity)
            );
        }
    }
}

fn archive(members: &[(&[u8], &[u8], u8)]) -> Vec<u8> {
    let mut out = b"EGGA\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00".to_vec();
    out.extend_from_slice(&END_SIG);
    for (id, (name, body, method)) in members.iter().enumerate() {
        let packed = if *method == 0 {
            body.to_vec()
        } else {
            let mut packed = Vec::new();
            let mut writer = DeflateWriter::new(&mut packed, 6).unwrap();
            std::io::Write::write_all(&mut writer, body).unwrap();
            writer.finish().unwrap();
            packed
        };
        out.extend_from_slice(&FILE_SIG);
        out.extend_from_slice(&(id as u32).to_le_bytes());
        out.extend_from_slice(&(body.len() as u64).to_le_bytes());
        out.extend_from_slice(&FILENAME_SIG);
        out.push(0);
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&END_SIG);
        out.extend_from_slice(&BLOCK_SIG);
        out.push(*method);
        out.push(0);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&crc32(body).to_le_bytes());
        out.extend_from_slice(&END_SIG);
        out.extend_from_slice(&packed);
    }
    out.extend_from_slice(&END_SIG);
    out
}

#[test]
fn windows_info_exposes_egg_specific_attributes() {
    let mut bytes = archive(&[(b"file.txt", b"data", 0)]);
    let block = bytes.windows(4).position(|part| part == BLOCK_SIG).unwrap();
    let mut info = vec![0x0b, 0x95, 0x86, 0x2c, 0, 9, 0];
    info.extend_from_slice(&[0; 8]);
    info.push(3);
    bytes.splice(block - END_SIG.len()..block - END_SIG.len(), info);
    let rows = EggCodec
        .scan(
            &mut Cursor::new(bytes),
            &Cancellation::default(),
            ScanLimits::default(),
        )
        .unwrap();
    assert_eq!(rows[0].details.attributes.as_deref(), Some("__HR"));
}

#[test]
fn comments_are_read_lazily_with_bounded_output() {
    let mut bytes = archive(&[(b"file.txt", b"data", 0)]);
    let block = bytes.windows(4).position(|part| part == BLOCK_SIG).unwrap();
    let mut comments = Vec::new();
    for text in ["中文注释".as_bytes(), b"second".as_slice()] {
        comments.extend_from_slice(&[0x72, 0x36, 0xc6, 0x04, 0]);
        comments.extend_from_slice(&(text.len() as u16).to_le_bytes());
        comments.extend_from_slice(text);
    }
    bytes.splice(block - END_SIG.len()..block - END_SIG.len(), comments);
    let control = Cancellation::default();
    let mut source = Cursor::new(bytes);
    let index = inspect(&mut source, &control, ScanLimits::default()).unwrap();
    let region = index.records[0].comment_region.unwrap();
    let (comment, truncated) = read_comment(&mut source, &control, region).unwrap();
    assert_eq!(comment, "中文注释\nsecond".as_bytes());
    assert!(!truncated);
    let mut malformed = source.into_inner();
    let last_byte = region.1 as usize - 1;
    malformed[last_byte] ^= 1;
    assert!(read_comment(&mut Cursor::new(malformed), &control, region).is_err());
}

#[test]
fn oversized_comment_is_shortened_without_rejecting_the_archive() {
    let mut bytes = archive(&[(b"file.txt", b"data", 0)]);
    let block = bytes.windows(4).position(|part| part == BLOCK_SIG).unwrap();
    let mut comment = vec![0x72, 0x36, 0xc6, 0x04, 1];
    comment.extend_from_slice(&65_536u32.to_le_bytes());
    comment.extend(std::iter::repeat_n(b'x', 65_536));
    bytes.splice(block - END_SIG.len()..block - END_SIG.len(), comment);
    let control = Cancellation::default();
    let mut source = Cursor::new(bytes);
    let index = inspect(&mut source, &control, ScanLimits::default()).unwrap();
    let (comment, truncated) = read_comment(
        &mut source,
        &control,
        index.records[0].comment_region.unwrap(),
    )
    .unwrap();
    assert_eq!(comment.len(), 65_535);
    assert!(truncated);
}

#[derive(Default)]
struct Sink(Vec<u8>);
impl DecodedSink for Sink {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.0.extend_from_slice(bytes);
        Ok(())
    }
}

#[test]
fn scans_and_decodes_store_and_deflate_members() {
    let bytes = archive(&[(b"one.txt", b"hello", 1), (b"two.bin", &[0, 1, 2, 3, 4], 0)]);
    let cancel = Cancellation::default();
    let mut source = Cursor::new(bytes);
    let rows = EggCodec
        .scan(&mut source, &cancel, ScanLimits::default())
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].format, xdzip_codec_api::Format::Egg);
    let mut payload = EggCodec.open_payload(&mut source, &rows, &cancel).unwrap();
    let mut sink = Sink::default();
    payload.decode(&rows[0], &mut sink, &cancel).unwrap();
    assert_eq!(sink.0, b"hello");
    sink.0.clear();
    payload.decode(&rows[1], &mut sink, &cancel).unwrap();
    assert_eq!(sink.0, [0, 1, 2, 3, 4]);
}

#[test]
fn unknown_method_is_visible_but_not_extractable() {
    let mut source = Cursor::new(archive(&[(b"unknown", b"body", 7)]));
    let rows = EggCodec
        .scan(&mut source, &Cancellation::default(), ScanLimits::default())
        .unwrap();
    assert!(rows[0].warning);
    assert!(!rows[0].payload_supported());
}

#[test]
fn rejects_wrong_magic_and_crc() {
    let mut bytes = archive(&[(b"bad", b"body", 1)]);
    bytes[0] ^= 1;
    assert_eq!(
        inspect(
            &mut Cursor::new(bytes),
            &Cancellation::default(),
            ScanLimits::default()
        ),
        Err(xdzip_codec_api::ScanError::Invalid)
    );
    let mut bytes = archive(&[(b"bad", b"body", 1)]);
    let block_crc = bytes
        .windows(4)
        .position(|window| window == BLOCK_SIG)
        .unwrap()
        + 4
        + 10;
    bytes[block_crc] ^= 1;
    let cancel = Cancellation::default();
    let mut source = Cursor::new(bytes);
    let rows = EggCodec
        .scan(&mut source, &cancel, ScanLimits::default())
        .unwrap();
    let mut payload = EggCodec.open_payload(&mut source, &rows, &cancel).unwrap();
    let mut sink = Sink::default();
    assert_eq!(
        payload.decode(&rows[0], &mut sink, &cancel),
        Err(DecodeError::Integrity)
    );
}
