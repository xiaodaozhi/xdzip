//! Independent author payloads in known physical ZIP record layouts.
use super::*;
use std::io::Cursor;
use xdzip_codec_api::payload::{DecodedSink, PayloadCodec};
const PHRASE: &[u8] = b"abracadabra abracadabra\n";
struct Bytes(Vec<u8>);
impl DecodedSink for Bytes {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), xdzip_codec_api::payload::DecodeError> {
        self.0.extend_from_slice(bytes);
        Ok(())
    }
}
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/streams")
            .join(name),
    )
    .unwrap()
}
#[test]
fn independent_methods_descriptors_and_physical_duplicates_decode_exactly() {
    let control = Cancellation::default();
    for (method, name) in [
        (9, "deflate64"),
        (12, "bzip2"),
        (14, "lzma"),
        (14, "lzma-no-eos"),
        (95, "xz"),
        (98, "ppmd"),
    ] {
        for descriptor in [false, true] {
            let name = format!(
                "zipx-{name}{}.zipx",
                if descriptor { "-descriptor" } else { "" }
            );
            let mut source = Cursor::new(fixture(&name));
            let rows = ZipCodec
                .scan(&mut source, &control, ScanLimits::default())
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].method, method);
            assert!(rows[0].payload_supported(), "{name}");
            let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
            let mut bytes = Bytes(Vec::new());
            reader.decode(&rows[0], &mut bytes, &control).unwrap();
            assert_eq!(bytes.0, PHRASE.repeat(6), "{name}");
        }
    }
    let mut source = Cursor::new(fixture("zipx-mixed.zipx"));
    let rows = ZipCodec
        .scan(&mut source, &control, ScanLimits::default())
        .unwrap();
    assert_eq!(rows.len(), 5);
    let subset = [rows[1].clone(), rows[4].clone()];
    let mut selected = ZipCodec
        .open_selected_payload(&mut source, &subset, &control)
        .unwrap();
    for (entry, expected) in subset
        .iter()
        .zip([PHRASE.repeat(6), b"distinct physical duplicate\n".to_vec()])
    {
        let mut bytes = Bytes(Vec::new());
        selected.decode(entry, &mut bytes, &control).unwrap();
        assert_eq!(bytes.0, expected);
    }
}

#[test]
fn sized_lzma_without_eos_still_requires_a_matching_descriptor() {
    let control = Cancellation::default();
    let mut bytes = fixture("zipx-lzma-no-eos-descriptor.zipx");
    let packed = bytes
        .windows(4)
        .position(|part| part == b"PK\x07\x08")
        .expect("owned signed descriptor");
    bytes[packed + 12] ^= 1;
    let mut source = Cursor::new(bytes);
    let rows = ZipCodec
        .scan(&mut source, &control, ScanLimits::default())
        .unwrap();
    let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
    let mut output = Bytes(Vec::new());
    assert_eq!(
        reader.decode(&rows[0], &mut output, &control),
        Err(xdzip_codec_api::payload::DecodeError::Integrity)
    );
    assert!(output.0.is_empty());
}

#[test]
fn wavpack_restores_bit_exact_wave_and_rejects_a_damaged_block() {
    use xdzip_codec_api::payload::DecodeError;
    use xdzip_crypto::SecretSha256;

    let control = Cancellation::default();
    for (name, size, expected) in [
        (
            "mono8",
            340,
            "d81fe81b6886d4fb3f5c16987a828f46743f5d721ef343dc0c1148074082781d",
        ),
        (
            "float",
            3168,
            "de3c5fabeb7c4439e4830628c9310bd473398d049e788cf586e9769054a5d4c3",
        ),
        (
            "stereo32",
            3162,
            "61539bee73496ad634a1e988b445d034a7a5933e6d7bab5d32ddf7a5558cedf5",
        ),
    ] {
        let packed = fixture(&format!("zipx-wavpack-{name}.zipx"));
        let mut source = Cursor::new(&packed);
        let rows = ZipCodec
            .scan(&mut source, &control, ScanLimits::default())
            .unwrap();
        assert_eq!(rows[0].method, 97);
        assert!(rows[0].payload_supported());
        let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        let mut output = Bytes(Vec::new());
        reader.decode(&rows[0], &mut output, &control).unwrap();
        assert_eq!(output.0.len(), size, "{name}");
        let mut hash = SecretSha256::new();
        hash.update(&output.0);
        let actual: String = hash
            .finish()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(actual, expected, "{name}");
        drop(reader);

        let mut corrupted = packed;
        let header = corrupted
            .windows(4)
            .position(|bytes| bytes == b"wvpk")
            .unwrap();
        corrupted[header + 28] ^= 1;
        let mut source = Cursor::new(corrupted);
        let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        let mut output = Bytes(Vec::new());
        assert_eq!(
            reader.decode(&rows[0], &mut output, &control),
            Err(DecodeError::Integrity)
        );
        assert!(output.0.is_empty());
    }
}

#[test]
fn mp3_restores_mpeg_frames_id3_and_implicit_arithmetic_padding() {
    use xdzip_codec_api::payload::DecodeError;
    use xdzip_crypto::SecretSha256;

    let control = Cancellation::default();
    for (name, size, expected) in [
        (
            "mono",
            32640,
            "fe99b37b077e520e06c84335e8e5a678de091473cddc0168111f1d24445bc2d6",
        ),
        (
            "stereo",
            32600,
            "d8f434fa82c6575e4f3f323d6cd89cc2b530be38ba40e34cf4f5aac9f12db542",
        ),
        (
            "vbr",
            22491,
            "a06d7b59d54217e35c4e2ad20510bdc2ca94db195ee86a56ddbe9e9bdd679cb7",
        ),
        (
            "crc",
            32832,
            "14189dc16d747b260d13c198fe916d86408de80365677aedbb7b695362753378",
        ),
        (
            "silence",
            56295,
            "1622e8e8da666e6b902581939539e5a869d0109579eeccda78567333f864da7e",
        ),
    ] {
        let bytes = fixture(&format!("zipx-mp3-{name}.zipx"));
        let mut source = Cursor::new(&bytes);
        let rows = ZipCodec
            .scan(&mut source, &control, ScanLimits::default())
            .unwrap();
        assert_eq!(rows[0].method, 94);
        assert!(rows[0].payload_supported());
        let mut opened = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        let mut out = Bytes(Vec::new());
        opened.decode(&rows[0], &mut out, &control).unwrap();
        assert_eq!(out.0.len(), size);
        let mut hash = SecretSha256::new();
        hash.update(&out.0);
        let digest: String = hash
            .finish()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(digest, expected, "{name}");
        drop(opened);

        let mut damaged = bytes;
        let start = damaged
            .windows(3)
            .position(|part| part == b"MS\x0a")
            .unwrap();
        damaged[start + rows[0].packed_size as usize / 2] ^= 0xa5;
        let mut source = Cursor::new(damaged);
        let mut opened = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        assert_eq!(
            opened.decode(&rows[0], &mut Bytes(Vec::new()), &control),
            Err(DecodeError::Integrity),
            "{name}"
        );
    }
}

#[test]
fn lzma_flag_sizes_properties_and_all_content_checks_are_mandatory() {
    let control = Cancellation::default();
    for name in ["deflate64", "bzip2", "lzma", "xz"] {
        let original = fixture(&format!("zipx-{name}.zipx"));
        let central = original
            .windows(4)
            .position(|bytes| bytes == b"PK\x01\x02")
            .unwrap();
        for kind in 0..4 {
            let mut bytes = original.clone();
            match kind {
                0 => {
                    bytes[14] ^= 1;
                    bytes[central + 16] ^= 1;
                }
                1 => {
                    bytes[22] ^= 1;
                    bytes[central + 24] ^= 1;
                }
                2 => {
                    bytes[37] ^= 255;
                }
                _ => {
                    bytes[8] ^= 1;
                }
            }
            let mut source = Cursor::new(bytes);
            let rows = ZipCodec
                .scan(&mut source, &control, ScanLimits::default())
                .unwrap();
            let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
            assert!(
                reader
                    .decode(&rows[0], &mut Bytes(Vec::new()), &control)
                    .is_err(),
                "{name} {kind}"
            );
        }
        if name == "lzma" {
            let mut bytes = original;
            bytes[6] &= !2;
            bytes[central + 8] &= !2;
            let mut source = Cursor::new(bytes);
            let rows = ZipCodec
                .scan(&mut source, &control, ScanLimits::default())
                .unwrap();
            let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
            assert!(
                reader
                    .decode(&rows[0], &mut Bytes(Vec::new()), &control)
                    .is_err()
            );
        }
    }
}
#[test]
fn ppmd_freeze_profile_refuses_to_decode() {
    let control = Cancellation::default();
    let mut bytes = fixture("zipx-ppmd.zipx");
    let start = 30
        + usize::from(u16::from_le_bytes([bytes[26], bytes[27]]))
        + usize::from(u16::from_le_bytes([bytes[28], bytes[29]]));
    bytes[start + 1] = (bytes[start + 1] & 0xf) | 0x20;
    let mut source = Cursor::new(bytes);
    let rows = ZipCodec
        .scan(&mut source, &control, ScanLimits::default())
        .unwrap();
    assert_eq!(rows[0].method, 98);
    let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
    assert_eq!(
        reader.decode(&rows[0], &mut Bytes(Vec::new()), &control),
        Err(xdzip_codec_api::payload::DecodeError::Unsupported)
    );
}

#[test]
fn dictionary_admission_fails_before_output_and_preserves_limit_classification() {
    let control = Cancellation::default();
    let mut bytes = fixture("zipx-lzma.zipx");
    // Local header 30, hello.txt 9, SDK header 4, properties byte 1.
    bytes[44..48].fill(255);
    let mut source = Cursor::new(bytes);
    let rows = ZipCodec
        .scan(&mut source, &control, ScanLimits::default())
        .unwrap();
    let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
    let mut output = Bytes(Vec::new());
    assert_eq!(
        reader.decode(&rows[0], &mut output, &control),
        Err(xdzip_codec_api::payload::DecodeError::Limit)
    );
    assert!(output.0.is_empty());
}

#[test]
fn legacy_methods_decode_owned_fixtures_and_refuse_damaged_spans() {
    let control = Cancellation::default();
    let mut cases = vec![
        ("shrink".to_owned(), 1, b"AAABAABAX".to_vec()),
        ("dcl".to_owned(), 10, b"AIAIAIAIAIAIA".to_vec()),
        ("dcl-coded".to_owned(), 10, b"ABABAB".to_vec()),
    ];
    for factor in 1..=4 {
        let size = (255 >> factor) + 9;
        let mut original = b"AB".repeat(usize::div_ceil(size, 2));
        original.truncate(size);
        original.push(144);
        cases.push((format!("reduce-{factor}"), factor as u16 + 1, original));
    }
    for profile in 0..4 {
        let size = 78 + usize::from(profile & 2 != 0);
        let mut original = b"AB".repeat(size.div_ceil(2));
        original.truncate(size);
        cases.push((format!("implode-{profile}"), 6, original));
    }
    for (label, method, expected) in cases {
        let contents = fixture(&format!("zip-legacy-{label}.zip"));
        let mut source = Cursor::new(contents.clone());
        let rows = ZipCodec
            .scan(&mut source, &control, ScanLimits::default())
            .unwrap();
        assert_eq!(rows[0].method, method);
        assert!(rows[0].payload_supported());
        let mut reader = ZipCodec.open_payload(&mut source, &rows, &control).unwrap();
        let mut output = Bytes(Vec::new());
        reader.decode(&rows[0], &mut output, &control).unwrap();
        assert_eq!(output.0, expected, "{label}");
        let packed = rows[0].packed_size;
        let start = 30
            + usize::from(u16::from_le_bytes([contents[26], contents[27]]))
            + usize::from(u16::from_le_bytes([contents[28], contents[29]]));
        let payload = &contents[start..start + packed as usize];
        let flags = u16::from_le_bytes([contents[6], contents[7]]);
        let mut short = xdzip_compression::LegacyZipReader::new(
            payload,
            method,
            flags,
            packed - 1,
            rows[0].size,
            || Ok(()),
        )
        .unwrap();
        assert!(
            std::io::Read::read_to_end(&mut short, &mut Vec::new()).is_err(),
            "{label}"
        );
    }
}
