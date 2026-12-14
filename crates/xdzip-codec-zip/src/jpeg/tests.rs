use super::*;

fn headers(rows: u16) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
    bytes.extend([1; 64]);
    bytes.extend([0xff, 0xc0, 0, 11, 8]);
    bytes.extend((rows * 8).to_be_bytes());
    bytes.extend([0, 8, 1, 1, 0x11, 0]);
    bytes.extend([0xff, 0xc4, 0, 38]);
    for table in [0, 0x10] {
        bytes.extend([table, 1]);
        bytes.extend([0; 16]);
    }
    bytes.extend([0xff, 0xdd, 0, 4, 0, 1]);
    bytes.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0]);
    bytes
}

fn bundle(into: &mut Vec<u8>, bytes: &[u8]) {
    into.extend((bytes.len() as u16).to_le_bytes());
    into.extend([0, 0]);
    into.extend(bytes);
}

fn single_block() -> (Vec<u8>, Vec<u8>) {
    let mut packed = vec![4, 0x10, 1, 0];
    let mut jpeg = headers(1);
    bundle(&mut packed, &jpeg);
    // All seven arithmetic decisions choose zero: six EOB bits and one DC bit.
    packed.extend([0; 3]);
    let tail = [0xff, 0xd9, 0x61, 0x62];
    bundle(&mut packed, &tail);
    jpeg.push(0x3f);
    jpeg.extend(tail);
    (packed, jpeg)
}

#[test]
fn jpeg_recovers_huffman_bits_and_preserves_every_metadata_byte() {
    let (packed, expected) = single_block();
    let cancel = Cancellation::default();
    let mut spent = 0;
    let mut reader = Reader::new(&*packed, packed.len() as u64, &cancel, |cost| {
        spent += cost;
        Ok(())
    });
    let mut actual = Vec::new();
    reader.read_to_end(&mut actual).unwrap();
    assert_eq!(actual, expected);
    assert!(spent >= 640);
}

#[test]
fn jpeg_enforces_bounded_input_and_checks_cancellation_before_decoding() {
    let (mut packed, _) = single_block();
    packed.push(0);
    let cancel = Cancellation::default();
    let mut out = Vec::new();
    let mut reader = Reader::new(&*packed, packed.len() as u64, &cancel, |_| Ok(()));
    assert_eq!(
        reader.read_to_end(&mut out).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    cancel.cancel();
    let mut reader = Reader::new(&*packed, packed.len() as u64, &cancel, |_| Ok(()));
    assert_eq!(
        reader
            .read_to_end(&mut out)
            .unwrap_err()
            .get_ref()
            .unwrap()
            .downcast_ref::<ScanError>(),
        Some(&ScanError::Cancelled)
    );
}
