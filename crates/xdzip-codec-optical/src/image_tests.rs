//! Small reproducible images, no mount or external archiver.
use super::*;
use sha1::{Digest, Sha1};
use std::io::Cursor;

struct Bytes(Vec<u8>);
impl DecodedSink for Bytes {
    fn write_chunk(&mut self, b: &[u8]) -> Result<(), DecodeError> {
        self.0.extend_from_slice(b);
        Ok(())
    }
}

fn assert_read(format: Format, bytes: &[u8], name: &str) {
    let codec = OpticalCodec { format };
    let mut source = Cursor::new(bytes);
    let ctrl = Cancellation::default();
    let rows = codec
        .scan(&mut source, &ctrl, ScanLimits::default())
        .unwrap();
    let entry = rows.iter().find(|row| row.display_name == name).unwrap();
    assert!(entry.payload_supported());
    let mut reader = codec.open_payload(&mut source, &rows, &ctrl).unwrap();
    let mut out = Bytes(vec![]);
    reader.decode(entry, &mut out, &ctrl).unwrap();
    assert_eq!(out.0, b"sample");
    ctrl.cancel();
    assert_eq!(
        reader.decode(entry, &mut out, &ctrl),
        Err(DecodeError::Cancelled)
    );
    drop(reader);
    let small = ScanLimits {
        entries: 1,
        ..ScanLimits::default()
    };
    assert_eq!(
        codec.scan(&mut source, &Cancellation::default(), small),
        Err(ScanError::Limit)
    );
    let mut stale = rows;
    stale.last_mut().unwrap().size += 1;
    assert!(matches!(
        codec.open_payload(&mut source, &stale, &Cancellation::default()),
        Err(DecodeError::Integrity)
    ));
}
fn fat() -> Vec<u8> {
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
    data[510..517].copy_from_slice(&[85, 170, 248, 255, 255, 255, 15]);
    data[1024..1035].copy_from_slice(b"FILE    TXT");
    data[1050] = 2;
    data[1052] = 6;
    data[1536..1542].copy_from_slice(b"sample");
    data
}
fn failed(format: Format, b: &[u8]) {
    assert!(
        OpticalCodec { format }
            .scan(
                &mut Cursor::new(b),
                &Cancellation::default(),
                ScanLimits::default()
            )
            .is_err()
    );
}
#[test]
fn damaged_fat_siblings_do_not_hide_a_valid_file() {
    let mut bytes = fat();
    bytes[38] = 0x29;
    bytes[43..54].copy_from_slice(b"MYDISK     ");
    bytes[1056..1067].copy_from_slice(b"BROKEN  BIN");
    bytes[1056 + 28] = 4;
    bytes[1088..1099].copy_from_slice(b"BADDIR     ");
    bytes[1088 + 11] = 16;
    let data = fixed_disk(bytes);
    assert_read(Format::Vhd, &data, "1 - FAT/FILE.TXT");
    let codec = OpticalCodec {
        format: Format::Vhd,
    };
    let entries = codec
        .scan(
            &mut Cursor::new(&data),
            &Cancellation::default(),
            ScanLimits::default(),
        )
        .unwrap();
    assert!(
        entries[0]
            .details
            .attributes
            .as_deref()
            .unwrap()
            .contains("MYDISK")
    );
    assert_eq!(entries.len(), 4);
    assert!(entries[2].warning && entries[3].warning);
}

#[test]
fn fixed_vhd_validates_footer_and_allocation() {
    let mut data = fixed_disk(fat());
    assert_read(Format::Vhd, &data, "1 - FAT/FILE.TXT");
    let last = data.len() - 1;
    data[last] = 1;
    failed(Format::Vhd, &data);
    data[last] = 0;
    data[515] = 2;
    data[516] = 0;
    failed(Format::Vhd, &data);
}
#[test]
fn gho_stored_partition_needs_exact_end_record() {
    let mut data = vec![0; 1054];
    data[..3].copy_from_slice(&[254, 239, 1]);
    data[512..522].copy_from_slice(&[3, 6, 0, 0, 216, 24, 47, 1, 20, 0]);
    data[542..545].copy_from_slice(&[254, 239, 2]);
    let part = fat();
    data.extend(((part.len() + 2) as u16).to_le_bytes());
    data.extend(part);
    data.extend([35, 0, 0, 0, 216, 24, 47, 1, 24, 0]);
    data.extend([0; 24]);
    assert_read(Format::Gho, &data, "1 - FAT/FILE.TXT");
    let mut two = data[..data.len() - 34].to_vec();
    two.extend_from_slice(&data[512..]);
    assert_read(Format::Gho, &two, "2 - FAT/FILE.TXT");
    data.pop();
    failed(Format::Gho, &data);
}
#[test]
fn ghost_file_records_require_matching_names_payload_crc_and_trailer() {
    use crate::disk::ghost::checksum;
    fn record(data: &mut Vec<u8>, kind: u32, bytes: &[u8]) {
        data.extend(kind.to_le_bytes());
        data.extend(0x012f18d8u32.to_le_bytes());
        data.extend((bytes.len() as u16).to_le_bytes());
        data.extend(bytes);
    }
    fn row(data: &mut Vec<u8>, name: &[u8; 11], dir: bool, size: u8) {
        let mut r = [0; 56];
        r[..11].copy_from_slice(name);
        r[11] = if dir { 16 } else { 0 };
        r[28] = size;
        let crc = checksum(0, &r[..32]);
        r[32..36].copy_from_slice(&crc.to_le_bytes());
        record(data, 0x104, &r);
    }
    assert_eq!(checksum(0, &[0; 32]), 0x12eed357);
    let mut b = vec![0; 512];
    b[..3].copy_from_slice(&[254, 239, 1]);
    b[8..10].fill(1);
    b[52] = 3;
    b[64..66].fill(1);
    b[67] = 18;
    let mut h = b.clone();
    h[2] = 3;
    b.resize(5120, 0);
    b.extend(h);
    let boot = &fat()[..512];
    record(&mut b, 0x117, boot);
    row(&mut b, b"DOCS       ", true, 0);
    row(&mut b, b"FILE    TXT", false, 6);
    let offset = b.len() + 10;
    record(&mut b, 0x102, b"sample");
    let mut sums = [0; 20];
    for dst in sums[..8].chunks_mut(4) {
        dst.copy_from_slice(&checksum(0, b"sample").to_le_bytes());
    }
    record(&mut b, 0x103, &sums);
    for _ in 0..2 {
        row(&mut b, &[0; 11], false, 0);
    }
    record(&mut b, 0x117, boot);
    b.resize(b.len() + 4608, 0);
    record(&mut b, 5, &[0]);
    let mut tail = [0; 24];
    put64(&mut tail, 8, 4619);
    put64(&mut tail, 16, 11);
    record(&mut b, 35, &tail);
    assert_read(Format::Gho, &b, "DOCS/FILE.TXT");
    let mut single = b[..b.len() - 34].to_vec();
    record(&mut single, 0x24, &[]);
    let mut trailer = tail;
    put64(&mut trailer, 0, 10);
    put64(&mut trailer, 8, 4629);
    put64(&mut trailer, 16, 21);
    record(&mut single, 0x23, &trailer);
    assert_read(Format::Gho, &single, "DOCS/FILE.TXT");
    let end = single.len();
    single[end - 44] = 0x25;
    failed(Format::Gho, &single);
    let mut protected = b.clone();
    protected[11] = 1;
    protected[5120 + 11] = 1;
    let codec = OpticalCodec {
        format: Format::Gho,
    };
    let scan = |password| {
        codec.scan_with_password(
            &mut Cursor::new(&protected),
            &Cancellation::default(),
            ScanLimits::default(),
            password,
        )
    };
    assert!(matches!(scan(None), Err(ScanError::PasswordRequired)));
    assert!(matches!(scan(Some("")), Err(ScanError::PasswordRequired)));
    assert!(matches!(
        scan(Some("incorrect")),
        Err(ScanError::WrongPassword)
    ));

    let mut pair = b[..5120].to_vec();
    for _ in 0..2 {
        pair.extend(&b[5120..b.len() - 34 - 11 - 4608]);
    }
    pair.resize(pair.len() + 4608, 0);
    for _ in 0..2 {
        record(&mut pair, 5, &[0]);
    }
    put64(&mut tail, 8, 4630);
    put64(&mut tail, 16, 22);
    record(&mut pair, 35, &tail);
    assert_read(Format::Gho, &pair, "2 - FAT/DOCS/FILE.TXT");

    let mut sectors = b[..5632].to_vec();
    sectors[10] = 1;
    sectors[5120 + 10] = 1;
    sectors[5120 + 2] = 2;
    sectors.extend(fat());
    for dst in sums[..8].chunks_mut(4) {
        dst.copy_from_slice(&checksum(0, &fat()).to_le_bytes());
    }
    record(&mut sectors, 0x703, &sums);
    sectors.resize(sectors.len() + 4608, 0);
    put64(&mut tail, 8, 4608);
    put64(&mut tail, 16, 0);
    record(&mut sectors, 35, &tail);
    assert_read(Format::Gho, &sectors, "1 - FAT/FILE.TXT");
    let mut short_pair = sectors.clone();
    short_pair.splice(
        5120..5120,
        sectors[5120..5632 + fat().len() + 30].iter().copied(),
    );
    assert_read(Format::Gho, &short_pair, "2 - FAT/FILE.TXT");
    short_pair[5632 + fat().len() + 10] ^= 1;
    failed(Format::Gho, &short_pair);
    sectors[5632 + 1536] ^= 1;
    failed(Format::Gho, &sectors);

    for (method, packed) in [
        (2, &[1, 0, 0, 0, 115, 97, 109, 112, 108, 101][..]),
        (
            10,
            &[120, 218, 43, 78, 204, 45, 200, 73, 5, 0, 8, 222, 2, 131][..],
        ),
    ] {
        let mut compressed = b.clone();
        compressed[3] = method;
        compressed[5123] = method;
        compressed[offset - 2..offset].copy_from_slice(&(packed.len() as u16).to_le_bytes());
        compressed.splice(offset..offset + 6, packed.iter().copied());
        assert_read(Format::Gho, &compressed, "DOCS/FILE.TXT");
    }
    b[offset] ^= 1;
    let codec = OpticalCodec {
        format: Format::Gho,
    };
    let mut source = Cursor::new(&b);
    let ctrl = Cancellation::default();
    let mut reader = codec
        .indexed_payload(&mut source, &ctrl, ScanLimits::default())
        .unwrap();
    assert_eq!(
        reader.decode_index(1, &mut Bytes(vec![]), &ctrl),
        Err(DecodeError::Integrity)
    );
    drop(reader);
    b[offset - 66] ^= 1;
    failed(Format::Gho, &b);
    b[offset - 66] ^= 1;
    b.pop();
    failed(Format::Gho, &b);
}
fn put64(b: &mut [u8], offset: usize, n: u64) {
    b[offset..offset + 8].copy_from_slice(&n.to_le_bytes());
}
fn wim(cycle: bool) -> Vec<u8> {
    let mut data = vec![0; 208];
    data[..8].copy_from_slice(b"MSWIM\0\0\0");
    data[8] = 208;
    data[13] = 13;
    data[14] = 1;
    data[40] = 1;
    data[42] = 1;
    data[44] = 1;
    let mut meta = vec![0; 240];
    meta[0] = 8;
    meta[8] = 104;
    meta[16] = 16;
    meta[24] = if cycle { 8 } else { 120 };
    meta[120] = 112;
    meta[128] = 32;
    meta[184..204].copy_from_slice(&Sha1::digest(b"sample"));
    meta[220] = 2;
    meta[222] = b'A';
    let mut table = vec![0; 100];
    for (i, b) in [meta.as_slice(), b"sample"].into_iter().enumerate() {
        let row = &mut table[i * 50..];
        put64(row, 0, b.len() as u64);
        if i == 0 {
            row[7] = 2;
        }
        put64(row, 8, data.len() as u64);
        put64(row, 16, b.len() as u64);
        row[24] = 1;
        row[26] = 1;
        row[30..50].copy_from_slice(&Sha1::digest(b));
        data.extend(b);
    }
    let pos = data.len() as u64;
    data[48] = 100;
    data[55] = 2;
    put64(&mut data, 56, pos);
    data[64] = 100;
    data.extend(table);
    data
}
#[test]
fn esd_solid_run_uses_logical_offsets_and_rejects_cross_resource_blobs() {
    let mut b = wim(false);
    let mut table = b.split_off(454);
    b.truncate(448);
    put64(&mut table, 58, 3);
    put64(&mut table, 66, 0);
    table[57] = 16;
    for data in [b"abc".as_slice(), b"sample"] {
        let mut row = [0u8; 50];
        put64(&mut row, 0, 20 + data.len() as u64);
        row[7] = 16;
        put64(&mut row, 8, b.len() as u64);
        put64(&mut row, 16, 1 << 32);
        row[24] = 1;
        table.extend(row);
        b.extend((data.len() as u64).to_le_bytes());
        b.extend(4096u32.to_le_bytes());
        b.extend(3u32.to_le_bytes());
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
    }
    let at = b.len();
    put64(&mut b, 56, at as u64);
    b[48] = 200;
    b[64] = 200;
    b.extend(table);
    assert_read(Format::Wim, &b, "1/A");
    put64(&mut b, at + 58, 2);
    failed(Format::Wim, &b);
}

#[test]
fn wim_checks_metadata_and_content_independently() {
    let mut b = wim(false);
    assert_read(Format::Wim, &b, "1/A");
    failed(Format::Wim, &wim(true));
    b[240] ^= 1;
    failed(Format::Wim, &b);
    b[240] ^= 1;
    b[448] ^= 1;
    let mut src = Cursor::new(b);
    let codec = OpticalCodec {
        format: Format::Wim,
    };
    let ctrl = Cancellation::default();
    let entries = codec.scan(&mut src, &ctrl, ScanLimits::default()).unwrap();
    let mut read = codec.open_payload(&mut src, &entries, &ctrl).unwrap();
    assert_eq!(
        read.decode(&entries[1], &mut Bytes(vec![]), &ctrl),
        Err(DecodeError::Integrity)
    );
}

// The first 32 KiB of our repeating UTF-8 test string as encoded by
// wimlib-imagex 1.14.4. These are chunk bodies, not container fixtures.
#[test]
fn independent_wim_chunks() {
    let bytes = "abc 12345 中文 test".repeat(1600);
    let expected = &bytes.as_bytes()[..32768];
    let packed = [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 80, 85, 85, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 85, 80, 0, 0, 0, 0, 0, 0, 80,
        4, 0, 0, 0, 0, 0, 0, 0, 0, 80, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 0,
        0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 240, 45, 248, 90, 131, 206, 194, 178,
        31, 124, 101, 124, 32, 75, 0, 0, 255, 231, 127,
    ];
    assert_eq!(
        xdzip_compression::wim_xpress(&packed, expected.len()).unwrap(),
        expected
    );
    assert!(xdzip_compression::wim_xpress(&packed[..packed.len() / 2], expected.len()).is_err());
    let packed = [
        0, 52, 0, 0, 0, 0, 80, 50, 34, 0, 158, 89, 253, 115, 219, 92, 32, 179, 209, 240, 88, 8,
        113, 174, 0, 20, 0, 0, 0, 0, 192, 0, 200, 0, 62, 66, 25, 253, 223, 247, 0, 172, 0, 0, 0, 0,
        0, 0, 64, 0, 254, 67, 255, 223, 94, 218, 28, 253, 215, 115, 70, 126, 125, 113, 177, 90,
        231, 79, 111, 73, 85, 213, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85,
        85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 85, 84, 85,
    ];
    assert_eq!(
        xdzip_compression::wim_lzx(&packed, expected.len()).unwrap(),
        expected
    );
    assert!(xdzip_compression::wim_lzx(&packed[..packed.len() / 2], expected.len()).is_err());
}

#[test]
fn wim_xml_is_a_label_only() {
    let mut b = wim(false);
    let xml = r#"<WIM><IMAGE INDEX="1"><NAME>Lab/Test</NAME><WINDOWS><ARCH>9</ARCH><VERSION><MAJOR>10</MAJOR><MINOR>0</MINOR><BUILD>26100</BUILD></VERSION></WINDOWS></IMAGE></WIM>"#;
    let bytes: Vec<_> = xml.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let p = b.len() as u64;
    put64(&mut b, 72, bytes.len() as u64 | 2 << 56);
    put64(&mut b, 80, p);
    put64(&mut b, 88, bytes.len() as u64);
    b.extend(bytes);
    assert_read(Format::Wim, &b, "1 - Lab_Test x64 10.0.26100/A");
}

#[test]
fn independent_lzms_chunk_and_cancel() {
    // wimlib-imagex 1.14.4, 128 KiB LZMS chunk containing repeated UTF-8.
    let b = [
        217, 79, 136, 247, 66, 212, 0, 0, 0, 128, 176, 114, 0, 32, 153, 23, 86, 249, 138, 190, 88,
        107, 14, 98, 201, 196, 128, 232, 229, 225, 129, 84, 100, 99, 98, 97,
    ];
    let expected = "abcdef xyz 12345 测试".repeat(5500);
    assert_eq!(
        crate::lzms::decode(&b, expected.len(), || Ok(())).unwrap(),
        expected.as_bytes()
    );
    assert_eq!(
        crate::lzms::decode(&b, expected.len(), || Err(ScanError::Cancelled)),
        Err(ScanError::Cancelled)
    );
    assert!(crate::lzms::decode(&b[..3], 100, || Ok(())).is_err());
}
struct Parts<const N: usize>(Cursor<Vec<u8>>, [u64; N]);
impl<const N: usize> std::io::Read for Parts<N> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(b)
    }
}
impl<const N: usize> std::io::Seek for Parts<N> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}
impl<const N: usize> ReadSource for Parts<N> {
    fn volume_lengths(&self) -> Option<&[u64]> {
        Some(&self.1)
    }
}
#[test]
fn split_resource_offsets_are_part_local_and_guid_bound() {
    let mut first = wim(false);
    first[16] = 8;
    first[42] = 2;
    let mut last = first[..208].to_vec();
    last[40] = 2;
    let mut row = first.split_off(first.len() - 50);
    first[48] = 50;
    first[64] = 50;
    last[48] = 50;
    last[64] = 50;
    put64(&mut last, 56, 214);
    row[24] = 2;
    put64(&mut row, 8, 208);
    last.extend_from_slice(b"sample");
    last.extend(row);
    let sizes = [first.len() as u64, last.len() as u64];
    first.extend(last);
    let mut source = Parts(Cursor::new(first), sizes);
    let codec = OpticalCodec {
        format: Format::Wim,
    };
    let ctrl = Cancellation::default();
    let mut out = Bytes(vec![]);
    codec
        .indexed_payload(&mut source, &ctrl, ScanLimits::default())
        .unwrap()
        .decode_index(1, &mut out, &ctrl)
        .unwrap();
    assert_eq!(out.0, b"sample");
    source.0.get_mut()[sizes[0] as usize + 24] = 1;
    assert!(matches!(
        codec.scan(&mut source, &ctrl, ScanLimits::default()),
        Err(ScanError::Invalid)
    ));
}

#[test]
fn differencing_vhd_resolves_an_inherited_sector_through_twelve_layers() {
    fn sum(bytes: &mut [u8], offset: usize) {
        bytes[offset..offset + 4].fill(0);
        let value = !bytes.iter().map(|&v| u32::from(v)).sum::<u32>();
        bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    }
    let base = fixed_disk(fat());
    let mut footer = base[8192..].to_vec();
    footer[16..24].copy_from_slice(&512u64.to_be_bytes());
    footer[63] = 4;
    let mut header = [0u8; 1024];
    header[..8].copy_from_slice(b"cxsparse");
    header[8..16].fill(255);
    header[16..24].copy_from_slice(&1536u64.to_be_bytes());
    header[25] = 1;
    header[31] = 1;
    header[32..36].copy_from_slice(&8192u32.to_be_bytes());
    let mut data = vec![];
    let mut sizes = [2560; 12];
    for id in (2..=12).rev() {
        footer[83] = id;
        sum(&mut footer, 64);
        header[55] = id - 1;
        sum(&mut header, 36);
        data.extend_from_slice(&footer);
        data.extend(header);
        data.extend([255; 512]);
        data.extend_from_slice(&footer);
    }
    sizes[11] = base.len() as u64;
    let mut base = base;
    base[8192 + 83] = 1;
    sum(&mut base[8192..], 64);
    data.extend(base);
    let mut source = Parts(Cursor::new(data), sizes);
    let codec = OpticalCodec {
        format: Format::Vhd,
    };
    let ctrl = Cancellation::default();
    let rows = codec
        .scan(&mut source, &ctrl, ScanLimits::default())
        .unwrap();
    let entry = rows
        .iter()
        .find(|row| row.display_name.ends_with("FILE.TXT"))
        .unwrap();
    let mut reader = codec.open_payload(&mut source, &rows, &ctrl).unwrap();
    let mut out = Bytes(vec![]);
    reader.decode(entry, &mut out, &ctrl).unwrap();
    assert_eq!(out.0, b"sample");
}

fn fixed_disk(mut volume: Vec<u8>) -> Vec<u8> {
    let mut footer = [0u8; 512];
    footer[..8].copy_from_slice(b"conectix");
    footer[11] = 2;
    footer[13] = 1;
    footer[16..24].fill(255);
    footer[48..56].copy_from_slice(&(volume.len() as u64).to_be_bytes());
    footer[63] = 2;
    let sum = !footer.iter().map(|&v| v as u32).sum::<u32>();
    footer[64..68].copy_from_slice(&sum.to_be_bytes());
    volume.extend(footer);
    volume
}
#[test]
fn exfat_contiguous_entry_needs_a_valid_set_checksum() {
    let mut b = vec![0u8; 64 * 512];
    b[3..11].copy_from_slice(b"EXFAT   ");
    b[72] = 64;
    b[80] = 24;
    b[84] = 1;
    b[88] = 25;
    b[92] = 39;
    b[96] = 2;
    b[108] = 9;
    b[110] = 1;
    b[510] = 85;
    b[511] = 170;
    let sum = b[..11 * 512]
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(i, 106 | 107 | 112))
        .fold(0u32, |s, (_, &x)| s.rotate_right(1).wrapping_add(x as u32));
    for word in b[11 * 512..12 * 512].as_chunks_mut::<4>().0 {
        *word = sum.to_le_bytes();
    }
    b[24 * 512 + 8..24 * 512 + 12].fill(255);
    let row = &mut b[25 * 512..25 * 512 + 96];
    row[0] = 0x85;
    row[1] = 2;
    row[4] = 32;
    row[32] = 0xc0;
    row[33] = 3;
    row[35] = 1;
    row[40] = 6;
    row[52] = 3;
    row[56] = 6;
    row[64] = 0xc1;
    row[66] = b'A';
    let check = row[..2]
        .iter()
        .chain(&row[4..])
        .fold(0u16, |s, &x| s.rotate_right(1).wrapping_add(x as u16));
    row[2..4].copy_from_slice(&check.to_le_bytes());
    b[26 * 512..26 * 512 + 6].copy_from_slice(b"sample");
    // Move the secondary slots into a nonadjacent cluster, leaving the
    // primary in the last slot of the first directory run.
    let mut fragmented = b.clone();
    fragmented[24 * 512 + 8..24 * 512 + 12].copy_from_slice(&4u32.to_le_bytes());
    fragmented[24 * 512 + 16..24 * 512 + 20].fill(255);
    fragmented[25 * 512..26 * 512].fill(1);
    fragmented[26 * 512 - 32..26 * 512].copy_from_slice(&b[25 * 512..25 * 512 + 32]);
    fragmented[27 * 512..27 * 512 + 64].copy_from_slice(&b[25 * 512 + 32..25 * 512 + 96]);
    assert_read(Format::Vhd, &fixed_disk(fragmented), "1 - exFAT/A");
    let mut bytes = fixed_disk(b);
    assert_read(Format::Vhd, &bytes, "1 - exFAT/A");
    bytes[25 * 512 + 66] = b'B';
    failed(Format::Vhd, &bytes);
}
#[test]
fn independent_partition_damage_preserves_the_healthy_file() {
    let mut data = vec![0u8; 33 * 512];
    data[510..512].copy_from_slice(&[85, 170]);
    for (slot, first) in [(446, 1), (462, 17)] {
        data[slot + 4] = 1;
        data[slot + 8] = first;
        data[slot + 12] = 16;
        let start = usize::from(first) * 512;
        data[start..start + 8192].copy_from_slice(&fat());
    }
    data[17 * 512 + 13] = 0;
    let disk = fixed_disk(data);
    let rows = OpticalCodec {
        format: Format::Vhd,
    }
    .scan(
        &mut Cursor::new(&disk),
        &Cancellation::default(),
        ScanLimits::default(),
    )
    .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[2].warning);
    assert_read(Format::Vhd, &disk, "1 - FAT/FILE.TXT");
}

#[test]
fn ext4_extents_do_not_escape_the_partition() {
    let mut b = vec![0u8; 32 * 1024];
    let s = &mut b[1024..2048];
    s[0] = 16;
    s[4] = 32;
    s[40] = 16;
    s[56] = 0x53;
    s[57] = 0xef;
    s[58] = 1;
    s[88] = 128;
    s[96] = 0x42;
    b[2048 + 8] = 4;
    for (id, mode, size, block) in [(2, 0x40, 1024u64, 8), (12, 0x80, 6, 9)] {
        let p = 4096 + (id - 1) * 128;
        let inode = &mut b[p..p + 128];
        inode[1] = mode;
        put64(inode, 4, size);
        inode[26] = 1;
        inode[34] = 8;
        inode[40..46].copy_from_slice(&[10, 243, 1, 0, 4, 0]);
        inode[56] = 1;
        inode[60] = block;
    }
    b[8192..8201].copy_from_slice(&[12, 0, 0, 0, 0, 4, 1, 1, b'A']);
    b[9216..9222].copy_from_slice(b"sample");
    let mut bytes = fixed_disk(b);
    assert_read(Format::Vhd, &bytes, "1 - ext4/A");
    for (journal, features, name) in [(0, 2, "ext2"), (4, 2, "ext3"), (4, 0x42, "ext4")] {
        let mut classic = bytes.clone();
        classic[1024 + 92] = journal;
        classic[1024 + 96] = features;
        let inode = 4096 + 11 * 128;
        for (offset, block) in [(4096 + 128, 8), (inode, 9)] {
            classic[offset + 34] = 0;
            classic[offset + 40..offset + 100].fill(0);
            classic[offset + 40] = block;
        }
        assert_read(Format::Vhd, &classic, &format!("1 - {name}/A"));
        // A single indirect pointer outside the partition must never reach the footer.
        put64(&mut classic, inode + 4, 13 * 1024);
        classic[inode + 88] = 32;
        failed(Format::Vhd, &classic);
    }
    bytes[4096 + 11 * 128 + 60] = 32;
    failed(Format::Vhd, &bytes);
}

#[test]
fn ghost_ntfs_separates_file_size_from_cluster_checksum() {
    for legacy in [false, true] {
        check_ntfs_file(legacy);
    }
}

fn check_ntfs_file(legacy: bool) {
    use crate::disk::ghost::checksum;
    fn command(buf: &mut Vec<u8>, kind: u8, id: u64) {
        let mut b = [0; 16];
        b[0] = 14;
        b[1] = kind;
        put64(&mut b, 7, id);
        b[15] = 15;
        buf.extend(b);
    }
    fn number(buf: &mut Vec<u8>, tag: u8, n: u64) {
        buf.push(tag);
        buf.extend(n.to_le_bytes());
        buf.push(if tag == 15 { 14 } else { 11 });
    }
    let padding = if legacy { 2048usize } else { 4608 };
    let mut b = vec![0; 1024 + padding];
    b[..3].copy_from_slice(&[254, 239, 1]);
    b[8..10].fill(1);
    b[52] = 3;
    b[64..66].fill(1);
    b[67] = 18;
    if legacy {
        b[52] = 10;
        b[65] = 0;
        b[67] = 0;
    }
    b.copy_within(0..512, 512 + padding);
    b[514 + padding] = 4;
    let mut header = [0u8; 2048];
    header[2..6].copy_from_slice(b"GHPR");
    header[529] = 2;
    header[535..543].copy_from_slice(b"NTFS    ");
    header[544] = 2;
    header[545] = 1;
    put64(&mut header, 572, 1024);
    command(&mut b, 1, 0);
    if legacy {
        header.copy_within(532..1044, 102);
        header[..102].fill(0);
        header[..4].copy_from_slice(&[3, 0, 1, 0]);
        header[612..614].copy_from_slice(&[85, 170]);
    }
    let header = &header[..if legacy { 864 } else { 2048 }];
    number(&mut b, 15, header.len() as u64);
    b.extend(header);
    number(&mut b, 10, u64::from(!checksum(!0, header)));
    for id in [5, 64] {
        command(&mut b, 4, id);
        number(&mut b, 15, 1024);
        let mut mft = [0u8; 1024];
        mft[..4].copy_from_slice(b"FILE");
        mft[20] = 56;
        mft[22] = if id == 5 { 3 } else { 1 };
        let end = if id == 5 {
            56
        } else {
            mft[56] = 48;
            mft[60] = 112;
            mft[72] = 82;
            mft[76] = 24;
            put64(&mut mft, 80, 5);
            mft[144] = 8;
            for (i, c) in b"file.bin".iter().enumerate() {
                mft[146 + 2 * i] = *c;
            }
            mft[168] = 128;
            mft[172] = 72;
            mft[176] = 1;
            put64(&mut mft, 216, 518);
            put64(&mut mft, 224, 518);
            // A named stream follows the main data. It is covered by the
            // checksum but never appended to the visible file.
            mft[240] = 128;
            mft[244] = 80;
            mft[248] = 1;
            mft[249] = 1;
            mft[250] = 72;
            mft[312] = b'X';
            put64(&mut mft, 280, 512);
            put64(&mut mft, 288, 512);
            put64(&mut mft, 296, 512);
            320
        };
        mft[end..end + 4].fill(255);
        mft[24..28].copy_from_slice(&((end + 8) as u32).to_le_bytes());
        b.extend(mft);
        if id == 5 {
            number(&mut b, 10, 0);
        }
    }
    command(&mut b, 32, 0);
    let attr = b.len() - 14;
    b[attr] = 0x80;
    command(&mut b, 2, 0);
    number(&mut b, 15, 1);
    let mut bytes = [42; 1024];
    bytes[512..518].copy_from_slice(b"sample");
    b.extend(&bytes[..512]);
    let ordinal = b.len() + 7;
    command(&mut b, 2, 1);
    number(&mut b, 15, 1);
    b.extend(&bytes[512..]);
    command(&mut b, 32, 0);
    let attr = b.len() - 14;
    b[attr] = 0x80;
    command(&mut b, 2, 0);
    number(&mut b, 15, 1);
    let offset = b.len();
    let ads = [13; 512];
    b.extend(ads);
    number(&mut b, 10, u64::from(!checksum(checksum(!0, &bytes), &ads)));
    b.resize(b.len() + padding, 0);
    b.extend([5, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0]);
    b.extend([35, 0, 0, 0, 216, 24, 47, 1, 24, 0]);
    b.extend(0u64.to_le_bytes());
    b.extend(((padding + 11) as u64).to_le_bytes());
    b.extend(11u64.to_le_bytes());
    let codec = OpticalCodec {
        format: Format::Gho,
    };
    for bad in [0, 2] {
        b[ordinal] = bad;
        assert!(
            codec
                .indexed_payload(
                    &mut Cursor::new(&b),
                    &Cancellation::default(),
                    ScanLimits::default()
                )
                .is_err()
        );
    }
    b[ordinal] = 1;
    for corrupt in [false, true] {
        if corrupt {
            b[offset + 511] ^= 1;
        }
        let mut source = Cursor::new(&b);
        let ctrl = Cancellation::default();
        let mut decoder = codec
            .indexed_payload(&mut source, &ctrl, ScanLimits::default())
            .unwrap();
        let mut sink = Bytes(vec![]);
        let result = decoder.decode_index(0, &mut sink, &ctrl);
        if corrupt {
            assert_eq!(result, Err(DecodeError::Integrity));
        } else {
            result.unwrap();
            assert_eq!(sink.0, bytes[..518]);
        }
    }
}
