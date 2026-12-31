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
fn fixed_vhd_validates_footer_and_allocation() {
    let mut data = fat();
    let mut tail = [0u8; 512];
    tail[..8].copy_from_slice(b"conectix");
    tail[11] = 2;
    tail[13] = 1;
    tail[16..24].fill(255);
    tail[48..56].copy_from_slice(&(data.len() as u64).to_be_bytes());
    tail[63] = 2;
    let checksum = !tail.iter().map(|b| *b as u32).sum::<u32>();
    tail[64..68].copy_from_slice(&checksum.to_be_bytes());
    data.extend(tail);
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
    data.pop();
    failed(Format::Gho, &data);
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
