use std::io::{self, SeekFrom};
use xdzip_codec_api::{Cancellation, EGG_MIXED_METHOD, ReadSource, ScanError, ScanLimits};
use xdzip_codec_deflate_member::source_error;
use xdzip_crypto::{SecretSha256, winzip_aes::Strength, zip_crypto::HEADER_LEN};

const MAX_INPUT: u64 = 24 * 1024 * 1024 * 1024;
const MAX_BLOCKS: usize = 200_000;
const EGG_MAGIC: [u8; 4] = [0x45, 0x47, 0x47, 0x41];
const END: [u8; 4] = [0x22, 0x82, 0xe2, 0x08];
const FILE: [u8; 4] = [0xe3, 0x90, 0x85, 0x0a];
const FILENAME: [u8; 4] = [0xac, 0x91, 0x85, 0x0a];
const COMMENT: [u8; 4] = [0x72, 0x36, 0xc6, 0x04];
const WINDOWS_INFO: [u8; 4] = [0x0b, 0x95, 0x86, 0x2c];
const POSIX_INFO: [u8; 4] = [0xe5, 0x22, 0xe9, 0x1e];
const ENCRYPT_INFO: [u8; 4] = [0x0f, 0x47, 0xd1, 0x08];
const BLOCK: [u8; 4] = [0x13, 0x0c, 0xb5, 0x02];
const SPLIT: [u8; 4] = [0x62, 0xa2, 0xf5, 0x24];
const SOLID: [u8; 4] = [0x60, 0xa0, 0xe5, 0x24];
const GLOBAL_ENCRYPT: [u8; 4] = [0xa8, 0x44, 0xd1, 0x08];
const SKIP: [u8; 4] = [0x00, 0x00, 0xff, 0xff];
const DUMMY: [u8; 4] = [0x07, 0x33, 0x46, 0x07];

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Encryption {
    ZipCrypto([u8; HEADER_LEN], u8),
    Authenticated {
        lea: bool,
        strength: Strength,
        salt: [u8; 16],
        verifier: [u8; 2],
        tag: [u8; 10],
    },
}
impl Encryption {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::ZipCrypto(..) => "ZipCrypto",
            Self::Authenticated {
                lea: false,
                strength: Strength::Bits128,
                ..
            } => "AES-128",
            Self::Authenticated { lea: false, .. } => "AES-256",
            Self::Authenticated {
                lea: true,
                strength: Strength::Bits128,
                ..
            } => "LEA-128",
            Self::Authenticated { lea: true, .. } => "LEA-256",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub header_offset: u64,
    pub payload_offset: u64,
    pub packed_size: u64,
    pub size: u64,
    pub method: u16,
    pub raw_name: Vec<u8>,
    pub(crate) file_id: u32,
    pub(crate) parent_id: Option<u32>,
    pub(crate) filename_encoding: FilenameEncoding,
    pub attributes: Option<u8>,
    /// Validated file-subheader range containing at least one comment.
    pub comment_region: Option<(u64, u64)>,
    pub directory: bool,
    pub link: bool,
    pub special_object: bool,
    pub encrypted: bool,
    pub(crate) encryption: Option<Encryption>,
    pub solid: bool,
    pub(crate) solid_offset: u64,
    pub(crate) solid_encryption: Option<&'static str>,
    pub split: bool,
    pub(crate) blocks: Vec<Block>,
}
impl Record {
    pub fn payload_supported(&self) -> bool {
        (!self.directory || (self.blocks.is_empty() && !self.encrypted))
            && !self.link
            && !self.special_object
            && (!self.encrypted || self.encryption_name().is_some())
            && self.methods_supported()
    }

    pub(crate) fn encryption_name(&self) -> Option<&'static str> {
        self.solid_encryption
            .or_else(|| self.encryption.as_ref().map(Encryption::name))
    }

    pub(crate) fn methods_supported(&self) -> bool {
        if self.solid {
            self.directory || matches!(self.method, 0..=4)
        } else {
            self.blocks
                .iter()
                .all(|block| matches!(block.method, 0..=4))
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FilenameEncoding {
    Utf8,
    Area(u16),
    Unavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Block {
    pub offset: u64,
    pub packed_size: u32,
    pub size: u32,
    pub method: u8,
    pub crc32: u32,
}

fn read_encryption(
    input: &mut Input<'_>,
    at: u64,
    length: u32,
    flags: u8,
) -> Result<Option<Encryption>, ScanError> {
    if flags & !1 != 0 || !matches!(length, 17 | 21 | 29) {
        return Ok(None);
    }
    let mut data = [0; 29];
    let data = &mut data[..length as usize];
    input.read(at, data)?;
    if data[0] == 0 && length == 17 {
        let mut header = [0; HEADER_LEN];
        header.copy_from_slice(&data[1..13]);
        return Ok(Some(Encryption::ZipCrypto(header, data[16])));
    }
    let strength = match (data[0], length) {
        (1 | 5, 21) => Strength::Bits128,
        (2 | 6, 29) => Strength::Bits256,
        _ => return Ok(None),
    };
    let salt_end = 1 + strength.salt_len();
    let mut salt = [0; 16];
    salt[..strength.salt_len()].copy_from_slice(&data[1..salt_end]);
    let verifier = [data[salt_end], data[salt_end + 1]];
    let mut tag = [0; 10];
    tag.copy_from_slice(&data[salt_end + 2..]);
    Ok(Some(Encryption::Authenticated {
        lea: matches!(data[0], 5 | 6),
        strength,
        salt,
        verifier,
        tag,
    }))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Index {
    pub records: Vec<Record>,
    pub(crate) solid: Option<SolidStream>,
    pub source_size: u64,
    pub input_used: u64,
    pub metadata_digest: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SolidStream {
    pub(crate) blocks: Vec<Block>,
    pub(crate) size: u64,
    pub(crate) portions: Vec<SolidPortion>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SolidPortion {
    pub(crate) blocks: usize,
    pub(crate) encryption: Option<Encryption>,
}

/// The link IDs and continuation payload boundary from a physical EGG volume.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VolumeHeader {
    pub id: u32,
    pub previous: u32,
    pub next: u32,
    pub payload_offset: u64,
}

/// Inspect only a physical volume's bounded prefix. The caller owns discovery
/// and must confirm the reciprocal volume IDs before reassembling the stream.
pub fn volume_header(
    source: &mut dyn ReadSource,
    length: u64,
    cancel: &Cancellation,
) -> Result<Option<VolumeHeader>, ScanError> {
    if length < 33 {
        return Ok(None);
    }
    let mut input = Input {
        source,
        cancel,
        size: length.min(65_536),
        left: 65_536,
        used: 0,
        hash: SecretSha256::new(),
    };
    let mut archive = [0; 14];
    input.read(0, &mut archive)?;
    if archive[..4] != EGG_MAGIC || archive[4..6] != [0, 1] || archive[10..] != [0; 4] {
        return Ok(None);
    }
    let id = dword(&archive[6..10]);
    let mut at = 14u64;
    let mut ids = None;
    loop {
        let mut marker = [0; 4];
        input.read(at, &mut marker)?;
        if marker == END {
            break;
        }
        if !matches!(marker, SPLIT | SOLID | GLOBAL_ENCRYPT | SKIP) {
            return Err(ScanError::Invalid);
        }
        let (flags, length, prefix) = extra(&mut input, at + 4)?;
        let payload_at = at + 4 + prefix;
        if flags != 0 || (ids.is_some_and(|(previous, _)| previous != 0)) {
            return Err(ScanError::Invalid);
        }
        if marker == SPLIT {
            if length != 8 || ids.is_some() {
                return Err(ScanError::Invalid);
            }
            let mut bytes = [0; 8];
            input.read(payload_at, &mut bytes)?;
            ids = Some((dword(&bytes[..4]), dword(&bytes[4..])));
        }
        at = payload_at + u64::from(length);
    }
    let Some((previous, next)) = ids else {
        return Ok(None);
    };
    if previous == 0 && next == 0 {
        return Ok(None);
    }
    if id == 0 || previous == id || next == id {
        return Err(ScanError::Invalid);
    }
    Ok(Some(VolumeHeader {
        id,
        previous,
        next,
        payload_offset: at + 4,
    }))
}

struct Input<'a> {
    source: &'a mut dyn ReadSource,
    cancel: &'a Cancellation,
    size: u64,
    left: u64,
    used: u64,
    hash: SecretSha256,
}
impl Input<'_> {
    fn read(&mut self, at: u64, out: &mut [u8]) -> Result<(), ScanError> {
        self.cancel.check()?;
        if at
            .checked_add(out.len() as u64)
            .is_none_or(|end| end > self.size)
        {
            return Err(ScanError::Invalid);
        }
        if out.len() as u64 > self.left {
            return Err(ScanError::Limit);
        }
        if self
            .source
            .seek(SeekFrom::Start(at))
            .map_err(|e| source_error(&e))?
            != at
        {
            return Err(ScanError::SourceChanged);
        }
        let mut used = 0usize;
        while used < out.len() {
            self.cancel.check()?;
            let n = match self.source.read(&mut out[used..]) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted && e.get_ref().is_none() => {
                    continue;
                }
                Err(e) => return Err(source_error(&e)),
                Ok(n) if n <= out.len() - used => n,
                Ok(_) => return Err(ScanError::Io),
            };
            if n == 0 {
                return Err(ScanError::SourceChanged);
            }
            self.used = self.used.checked_add(n as u64).ok_or(ScanError::Limit)?;
            self.left = self.left.checked_sub(n as u64).ok_or(ScanError::Limit)?;
            used += n;
        }
        self.hash.update(out);
        Ok(())
    }
}

fn word(bytes: &[u8]) -> u16 {
    u16::from_le_bytes(bytes.try_into().expect("fixed EGG field"))
}
fn dword(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().expect("fixed EGG field"))
}
fn qword(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("fixed EGG field"))
}

fn extra(input: &mut Input<'_>, at: u64) -> Result<(u8, u32, u64), ScanError> {
    let mut prefix = [0u8; 5];
    input.read(at, &mut prefix[..3])?;
    let flags = prefix[0];
    let (prefix_len, size) = if flags & 1 == 0 {
        (3, u64::from(word(&prefix[1..3])))
    } else {
        input.read(at + 3, &mut prefix[3..5])?;
        (5, u64::from(dword(&prefix[1..5])))
    };
    Ok((
        flags,
        u32::try_from(size).map_err(|_| ScanError::Limit)?,
        prefix_len,
    ))
}

/// Read display comments from an already validated subheader range. The range
/// grants no payload or output authority. Source changes and I/O failures remain
/// errors; very large comments or pathological header counts are shortened.
pub fn read_comment(
    source: &mut dyn ReadSource,
    cancel: &Cancellation,
    region: (u64, u64),
) -> Result<(Vec<u8>, bool), ScanError> {
    const CAPTURE: usize = 65_535;
    const HEADER_WORK: usize = 1024 * 1024;
    let (mut at, end) = region;
    let mut text = String::new();
    let mut work = 0usize;
    let mut truncated = false;
    let mut ended = false;
    while at < end {
        cancel.check()?;
        if work >= HEADER_WORK {
            truncated = true;
            break;
        }
        if at.checked_add(4).is_none_or(|next| next > end) {
            return Err(ScanError::Invalid);
        }
        source
            .seek(SeekFrom::Start(at))
            .map_err(|e| source_error(&e))?;
        let mut marker = [0; 4];
        source
            .read_exact(&mut marker)
            .map_err(|e| source_error(&e))?;
        at = at.checked_add(4).ok_or(ScanError::Invalid)?;
        work += 4;
        if marker == END {
            if at != end {
                return Err(ScanError::Invalid);
            }
            ended = true;
            break;
        }
        if at.checked_add(3).is_none_or(|next| next > end) {
            return Err(ScanError::Invalid);
        }
        let mut prefix = [0; 5];
        source
            .read_exact(&mut prefix[..3])
            .map_err(|e| source_error(&e))?;
        let width = if prefix[0] & 1 != 0 {
            if at.checked_add(5).is_none_or(|next| next > end) {
                return Err(ScanError::Invalid);
            }
            source
                .read_exact(&mut prefix[3..5])
                .map_err(|e| source_error(&e))?;
            5
        } else {
            3
        };
        work += width;
        let length = if width == 3 {
            u64::from(word(&prefix[1..3]))
        } else {
            u64::from(dword(&prefix[1..5]))
        };
        let payload = at.checked_add(width as u64).ok_or(ScanError::Invalid)?;
        at = payload
            .checked_add(length)
            .filter(|n| *n <= end)
            .ok_or(ScanError::Invalid)?;
        if marker != COMMENT || prefix[0] & 4 != 0 || length == 0 {
            continue;
        }
        if !text.is_empty() {
            if text.len() == CAPTURE {
                truncated = true;
                break;
            }
            text.push('\n');
        }
        let remaining = CAPTURE.saturating_sub(text.len());
        let count = usize::try_from(length.min(remaining as u64)).map_err(|_| ScanError::Limit)?;
        let mut raw = vec![0; count];
        source.read_exact(&mut raw).map_err(|e| source_error(&e))?;
        let decoded = if prefix[0] & 8 == 0 {
            String::from_utf8_lossy(&raw).into_owned()
        } else {
            xdzip_codec_api::names::escaped_bytes(&raw)
        };
        let mut keep = decoded.len().min(remaining);
        while !decoded.is_char_boundary(keep) {
            keep -= 1;
        }
        text.push_str(&decoded[..keep]);
        if count as u64 != length || keep != decoded.len() {
            truncated = true;
            break;
        }
    }
    if !ended && !truncated {
        return Err(ScanError::Invalid);
    }
    Ok((text.into_bytes(), truncated))
}

pub fn inspect(
    source: &mut dyn ReadSource,
    cancel: &Cancellation,
    limits: ScanLimits,
) -> Result<Index, ScanError> {
    cancel.check()?;
    let assembled = source
        .volume_lengths()
        .is_some_and(|lengths| lengths.len() > 1);
    let size = source
        .seek(SeekFrom::End(0))
        .map_err(|e| source_error(&e))?;
    if !(14..=MAX_INPUT).contains(&size) {
        return Err(ScanError::Invalid);
    }
    let mut input = Input {
        source,
        cancel,
        size,
        left: limits.read_bytes.min(64 * 1024 * 1024),
        used: 0,
        hash: SecretSha256::new(),
    };
    let mut header = [0u8; 14];
    input.read(0, &mut header)?;
    if header[..4] != EGG_MAGIC || header[10..14].iter().any(|b| *b != 0) {
        return Err(ScanError::Invalid);
    }
    let mut at = 14u64;
    let mut split = false;
    let mut seen_split = false;
    let mut solid = false;
    let mut encrypted = false;
    let mut marker = [0u8; 4];
    loop {
        input.read(at, &mut marker)?;
        if marker == END {
            at += 4;
            break;
        }
        let (flags, length, prefix_len) = match marker {
            SPLIT | SOLID | GLOBAL_ENCRYPT | SKIP => extra(&mut input, at + 4)?,
            _ => return Err(ScanError::Invalid),
        };
        if flags != 0 || length > limits.read_bytes.min(64 * 1024 * 1024) as u32 {
            return Err(ScanError::Invalid);
        }
        if marker == SPLIT {
            if length != 8 || seen_split {
                return Err(ScanError::Invalid);
            }
            seen_split = true;
            let mut links = [0; 8];
            input.read(at + 4 + prefix_len, &mut links)?;
            let previous = dword(&links[..4]);
            let next = dword(&links[4..]);
            split = previous != 0 || next != 0;
            if split && !assembled {
                return Err(ScanError::MissingVolume);
            }
            if split && (previous != 0 || next == 0) {
                return Err(ScanError::Invalid);
            }
        }
        if marker == SOLID {
            if length != 0 {
                return Err(ScanError::Invalid);
            }
            solid = true;
        }
        if marker == GLOBAL_ENCRYPT {
            encrypted = true;
        }
        at = at
            .checked_add(4 + prefix_len + u64::from(length))
            .ok_or(ScanError::Invalid)?;
    }
    if assembled && !split {
        return Err(ScanError::Invalid);
    }
    let mut records = Vec::new();
    let mut solid_blocks = Vec::new();
    let mut solid_declared = 0u64;
    let mut solid_decoded = 0u64;
    let mut solid_encrypted = encrypted;
    let mut solid_unsupported_encryption = encrypted;
    let mut solid_portions = Vec::new();
    let mut names = 0usize;
    let mut block_count = 0;
    loop {
        input.read(at, &mut marker)?;
        if marker == END {
            at += 4;
            if at != size {
                return Err(ScanError::Invalid);
            }
            break;
        }
        if split && marker == DUMMY {
            let (flags, length, prefix_len) = extra(&mut input, at + 4)?;
            if flags != 0 {
                return Err(ScanError::Invalid);
            }
            at += 4 + prefix_len + u64::from(length);
            continue;
        }
        if marker != FILE {
            return Err(ScanError::Invalid);
        }
        let header_at = at;
        let mut fh = [0u8; 12];
        input.read(at + 4, &mut fh)?;
        let file_id = dword(&fh[..4]);
        let decoded_size = qword(&fh[4..12]);
        at += 16;
        let mut raw_name = None;
        let mut parent_id = None;
        let mut filename_encoding = FilenameEncoding::Utf8;
        let mut entry_encrypted = encrypted;
        let mut has_encryption_header = false;
        let mut entry_encryption = None;
        let mut posix_kind = None;
        let mut attributes = None;
        let mut has_comment = false;
        loop {
            input.read(at, &mut marker)?;
            if marker == END {
                at += 4;
                break;
            }
            if !matches!(
                marker,
                FILENAME | COMMENT | WINDOWS_INFO | POSIX_INFO | ENCRYPT_INFO
            ) {
                return Err(ScanError::Invalid);
            }
            let (flags, length, prefix_len) = extra(&mut input, at + 4)?;
            let payload = at + 4 + prefix_len;
            if payload
                .checked_add(u64::from(length))
                .is_none_or(|end| end > size)
            {
                return Err(ScanError::Invalid);
            }
            if marker == FILENAME {
                if raw_name.is_some() || length == 0 {
                    return Err(ScanError::Invalid);
                }
                if length as usize > limits.name_bytes.min(4096) + 6 {
                    return Err(ScanError::Limit);
                }
                let mut body = vec![0u8; length as usize];
                input.read(payload, &mut body)?;
                let mut cursor = 0usize;
                if flags & 8 != 0 {
                    if body.len() < 2 {
                        return Err(ScanError::Invalid);
                    }
                    filename_encoding = FilenameEncoding::Area(word(&body[..2]));
                    cursor += 2;
                }
                if flags & 16 != 0 {
                    if body.len() < cursor + 4 {
                        return Err(ScanError::Invalid);
                    }
                    parent_id = Some(dword(&body[cursor..cursor + 4]));
                    cursor += 4;
                }
                if flags & 4 != 0 {
                    entry_encrypted = true;
                }
                if flags & !(1 | 8 | 16) != 0 {
                    filename_encoding = FilenameEncoding::Unavailable;
                }
                if flags & 1 != 0 {
                    return Err(ScanError::Invalid);
                }
                if cursor == body.len() {
                    return Err(ScanError::Invalid);
                }
                raw_name = Some(body[cursor..].to_vec());
            } else if marker == WINDOWS_INFO {
                if length != 9 || attributes.is_some() {
                    return Err(ScanError::Invalid);
                }
                let mut value = [0];
                input.read(payload + 8, &mut value)?;
                attributes = Some(value[0]);
            } else if marker == POSIX_INFO {
                if length != 20 || posix_kind.is_some() {
                    return Err(ScanError::Invalid);
                }
                let mut value = [0; 4];
                input.read(payload, &mut value)?;
                posix_kind = Some(dword(&value) & 0o170000);
            } else if marker == ENCRYPT_INFO {
                if has_encryption_header {
                    return Err(ScanError::Invalid);
                }
                has_encryption_header = true;
                entry_encryption = read_encryption(&mut input, payload, length, flags)?;
            } else if marker == COMMENT {
                has_comment = true;
            }
            at = payload + u64::from(length);
        }
        let raw_name = raw_name.ok_or(ScanError::Invalid)?;
        let comment_region = has_comment.then_some((header_at + 16, at));
        if raw_name.len() > limits.name_bytes.min(4096) {
            return Err(ScanError::Limit);
        }
        names = names.checked_add(raw_name.len()).ok_or(ScanError::Limit)?;
        if names > limits.total_name_bytes.min(16 * 1024 * 1024) {
            return Err(ScanError::Limit);
        }
        let mut blocks = Vec::<Block>::new();
        let mut method = 0u16;
        let mut packed_size = 0u64;
        let mut size_decoded = 0u64;
        let mut payload_offset = at;
        input.read(at, &mut marker)?;
        while marker == BLOCK {
            if block_count == MAX_BLOCKS {
                return Err(ScanError::Limit);
            }
            block_count += 1;
            let mut bh = [0u8; 14];
            input.read(at + 4, &mut bh)?;
            let block_method = bh[0];
            let unpack = dword(&bh[2..6]);
            let pack = dword(&bh[6..10]);
            let block_crc = dword(&bh[10..14]);
            let mut end = [0u8; 4];
            input.read(at + 18, &mut end)?;
            if end != END {
                return Err(ScanError::Invalid);
            }
            let data = at + 22;
            if data
                .checked_add(u64::from(pack))
                .is_none_or(|end| end > size)
            {
                return Err(ScanError::Invalid);
            }
            if blocks.is_empty() {
                method = u16::from(block_method);
                payload_offset = data;
            } else if method != u16::from(block_method) {
                method = EGG_MIXED_METHOD;
            }
            size_decoded = size_decoded
                .checked_add(u64::from(unpack))
                .ok_or(ScanError::Limit)?;
            if !solid && size_decoded > decoded_size {
                return Err(ScanError::Invalid);
            }
            packed_size += u64::from(pack);
            blocks.try_reserve(1).map_err(|_| ScanError::Limit)?;
            blocks.push(Block {
                offset: data,
                packed_size: pack,
                size: unpack,
                method: block_method,
                crc32: block_crc,
            });
            at = data + u64::from(pack);
            input.read(at, &mut marker)?;
        }
        let link = attributes.is_some_and(|value| value & 8 != 0) || posix_kind == Some(0o120000);
        let special_object =
            posix_kind.is_some_and(|kind| !matches!(kind, 0 | 0o040000 | 0o100000 | 0o120000));
        let directory = !link
            && !special_object
            && (attributes.is_some_and(|value| value & 0x80 != 0)
                || posix_kind == Some(0o040000)
                || (attributes.is_none()
                    && posix_kind.is_none()
                    && blocks.is_empty()
                    && (!solid || raw_name.ends_with(b"/") || raw_name.ends_with(b"\\"))));
        if (!solid && decoded_size != size_decoded) || (solid && directory && decoded_size != 0) {
            return Err(ScanError::Invalid);
        }
        if records.len() >= limits.entries.min(xdzip_codec_api::MAX_ENTRIES) {
            return Err(ScanError::Limit);
        }
        let solid_offset = solid_declared;
        if solid {
            solid_declared = solid_declared
                .checked_add(decoded_size)
                .ok_or(ScanError::Limit)?;
            solid_decoded = solid_decoded
                .checked_add(size_decoded)
                .ok_or(ScanError::Limit)?;
            solid_encrypted |= entry_encrypted || has_encryption_header;
            solid_unsupported_encryption |=
                entry_encrypted || (has_encryption_header && entry_encryption.is_none());
            if !blocks.is_empty() {
                solid_portions
                    .try_reserve(1)
                    .map_err(|_| ScanError::Limit)?;
                solid_portions.push(SolidPortion {
                    blocks: blocks.len(),
                    encryption: entry_encryption.take(),
                });
            }
            solid_blocks
                .try_reserve(blocks.len())
                .map_err(|_| ScanError::Limit)?;
            solid_blocks.append(&mut blocks);
            packed_size = 0;
        }
        records.push(Record {
            header_offset: header_at,
            payload_offset,
            packed_size,
            size: decoded_size,
            method,
            raw_name,
            file_id,
            parent_id,
            filename_encoding,
            attributes,
            comment_region,
            directory,
            link,
            special_object,
            encrypted: entry_encrypted || has_encryption_header,
            encryption: entry_encryption.filter(|_| !entry_encrypted),
            solid,
            solid_offset,
            solid_encryption: None,
            split,
            blocks,
        });
    }
    if records.is_empty() {
        return Err(ScanError::Invalid);
    }
    if solid {
        if solid_declared != solid_decoded {
            return Err(ScanError::Invalid);
        }
        let first = solid_blocks.first().map_or(0, |block| block.method);
        let method = if solid_blocks.iter().all(|block| block.method == first) {
            u16::from(first)
        } else {
            EGG_MIXED_METHOD
        };
        let mut names = solid_portions
            .iter()
            .filter_map(|part| part.encryption.as_ref().map(Encryption::name));
        let label = if solid_unsupported_encryption {
            None
        } else {
            names.next().map(|first| {
                if names.all(|name| name == first) {
                    first
                } else {
                    "Mixed EGG encryption"
                }
            })
        };
        for record in &mut records {
            if !record.directory {
                record.method = method;
                record.encrypted = solid_encrypted;
                record.encryption = None;
                record.solid_encryption = label;
            }
        }
    }
    Ok(Index {
        records,
        solid: solid.then_some(SolidStream {
            blocks: solid_blocks,
            size: solid_decoded,
            portions: solid_portions,
        }),
        source_size: size,
        input_used: input.used,
        metadata_digest: *input.hash.finish(),
    })
}
