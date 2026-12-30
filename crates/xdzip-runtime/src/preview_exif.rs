//! A read-only subset of JPEG EXIF. Never follow nested IFDs or decode thumbnails.

/// Orientation, manufacturer, model and date from the first EXIF directory.
pub fn jpeg_metadata(bytes: &[u8]) -> [String; 4] {
    jpeg_directory(bytes)
        .and_then(directory)
        .unwrap_or_default()
}

fn jpeg_directory(bytes: &[u8]) -> Option<&[u8]> {
    let mut data = bytes.strip_prefix(&[0xff, 0xd8])?;
    for _ in 0..128 {
        let tag = data.strip_prefix(&[0xff])?;
        if matches!(tag.first()?, 0xda | 0xd9) {
            return None;
        }
        let size = usize::from(u16::from_be_bytes(tag.get(1..3)?.try_into().ok()?));
        let payload = tag.get(3..1 + size)?;
        if let Some(tiff) = payload.strip_prefix(b"Exif\0\0") {
            return Some(tiff);
        }
        data = tag.get(1 + size..)?;
    }
    None
}

fn directory(data: &[u8]) -> Option<[String; 4]> {
    let little = match data.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = |s: &[u8]| -> Option<u16> {
        let n = s.get(..2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(n)
        } else {
            u16::from_be_bytes(n)
        })
    };
    let long = |s: &[u8]| -> Option<usize> {
        let n = s.get(..4)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(n)
        } else {
            u32::from_be_bytes(n)
        } as usize)
    };
    let table = data.get(long(data.get(4..)?)?..)?;
    let mut fields: [String; 4] = Default::default();
    for row in table
        .get(2..)?
        .as_chunks::<12>()
        .0
        .iter()
        .take(usize::from(short(table)?).min(256))
    {
        let kind = short(&row[2..])?;
        let count = long(&row[4..])?;
        let value = &row[8..];
        let field = match short(row)? {
            0x112 if kind == 3 && count == 1 => {
                let n = short(value)?;
                if (1..=8).contains(&n) {
                    fields[0] = n.to_string();
                }
                continue;
            }
            0x10f => 1,
            0x110 => 2,
            0x132 => 3,
            _ => continue,
        };
        if kind != 2 || !(2..=96).contains(&count) {
            continue;
        }
        let source = if count <= 4 {
            Some(value)
        } else {
            data.get(long(value)?..)
        };
        if let Some(raw) = source
            .and_then(|s| s.get(..count))
            .and_then(|s| s.strip_suffix(&[0]))
            && raw.iter().all(|b| (32..=126).contains(b))
        {
            fields[field] = String::from_utf8_lossy(raw).trim().to_owned();
        }
    }
    Some(fields)
}

#[test]
fn reads_bounded_exif_without_following_bad_offsets() {
    for (data, expected) in [
        (&b"II*\0\x08\0\0\0\x02\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\x10\x01\x02\0\x04\0\0\0Cam\0"[..], ["6","","Cam",""]),
        (&b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x08\0\0\x01\x10\0\x02\0\0\0\x08\xff\xff\xff\xff"[..], ["8","","",""])
    ] {
        let mut jpeg=vec![255,216,255,225,0,(data.len()+8) as u8];
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(data);
        assert_eq!(jpeg_metadata(&jpeg),expected);
        for cut in 0..jpeg.len() {assert_eq!(jpeg_metadata(&jpeg[..cut]),["";4]);}
    }
}
