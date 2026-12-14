use crate::{
    Index,
    header::{Block, Encryption, Record, SolidStream},
    inspect,
};
use std::ops::Range;
use xdzip_codec_api::{
    Cancellation, ReadSource, ScanLimits,
    payload::{DecodeError, DecodedSink},
};
use xdzip_codec_deflate_member::{
    Member, MemberCipher, MemberReader, Method, SolidCipher, scan_error,
};
use xdzip_crypto::{winzip_aes::AuthenticatedCtr, zip_crypto::ZipCrypto};

const SOLID_CACHE_BYTES: u64 = 16 * 1024 * 1024;
const SOLID_PASSWORD_ATTEMPTS: usize = 8192;

/// One frozen EGG container instance with cumulative input, work and output budgets.
pub struct Reader<'a> {
    index: Index,
    payload: MemberReader<'a>,
    solid: SolidPayload,
}
impl<'a> Reader<'a> {
    /// Rescan complete metadata and bind it to the caller's exact snapshot before output.
    pub fn open(
        source: &'a mut dyn ReadSource,
        snapshot: &Index,
        cancel: &'a Cancellation,
    ) -> Result<Self, DecodeError> {
        let result = Self::fresh(source, cancel)?;
        if &result.index != snapshot {
            return Err(DecodeError::Integrity);
        }
        Ok(result)
    }
    pub(crate) fn fresh(
        source: &'a mut dyn ReadSource,
        cancel: &'a Cancellation,
    ) -> Result<Self, DecodeError> {
        let index = inspect(source, cancel, ScanLimits::default()).map_err(scan_error)?;
        let payload = MemberReader::new(source, cancel, index.input_used)?;
        Ok(Self {
            index,
            payload,
            solid: SolidPayload {
                cache: None,
                credit: 0,
                derivations_left: SOLID_PASSWORD_ATTEMPTS,
            },
        })
    }
    /// Return the frozen physical index.
    pub fn index(&self) -> &Index {
        &self.index
    }
    /// Decode one physical member and validate its size, termination and CRC-32.
    pub fn decode(
        &mut self,
        at: usize,
        sink: &mut dyn DecodedSink,
        cancel: &Cancellation,
    ) -> Result<(), DecodeError> {
        self.decode_with_password(at, sink, cancel, None)
    }
    pub(crate) fn decode_with_password(
        &mut self,
        at: usize,
        sink: &mut dyn DecodedSink,
        cancel: &Cancellation,
        password: Option<&str>,
    ) -> Result<(), DecodeError> {
        let result = (|| {
            cancel.check().map_err(scan_error)?;
            let record = self.index.records.get(at).ok_or(DecodeError::Integrity)?;
            if !record.payload_supported() {
                return Err(DecodeError::Unsupported);
            }
            if record
                .blocks
                .iter()
                .any(|block| block.method == 0 && block.packed_size != block.size)
            {
                return Err(DecodeError::Integrity);
            }
            let cipher = if let Some(profile) = &record.encryption {
                let password = password.ok_or(DecodeError::PasswordRequired)?;
                Some(open_cipher(profile, password)?)
            } else {
                None
            };
            Ok((record, cipher))
        })();
        match result {
            Ok((record, _)) if record.solid => {
                let group = self.index.solid.as_ref().ok_or(DecodeError::Integrity)?;
                self.solid
                    .deliver(&mut self.payload, group, record, sink, cancel, password)
            }
            Ok((record, cipher)) => self.payload.decode_encrypted_blocks(
                Ok(record.blocks.iter().map(member)),
                sink,
                cancel,
                cipher,
            ),
            Err(error) => self.payload.decode(Err(error), sink, cancel),
        }
    }
}

fn open_cipher(profile: &Encryption, password: &str) -> Result<MemberCipher, DecodeError> {
    Ok(match profile {
        Encryption::ZipCrypto(header, verifier) => MemberCipher::ZipCrypto(
            ZipCrypto::new(password.as_bytes(), *header, *verifier)
                .ok_or(DecodeError::WrongPassword)?,
        ),
        Encryption::Authenticated {
            lea,
            strength,
            salt,
            verifier,
            tag,
        } => {
            let open = if *lea {
                AuthenticatedCtr::open_egg_lea
            } else {
                AuthenticatedCtr::open
            };
            let cipher = open(*strength, password, &salt[..strength.salt_len()], *verifier)
                .map_err(|_| DecodeError::Integrity)?
                .ok_or(DecodeError::WrongPassword)?;
            MemberCipher::Authenticated(Box::new(cipher), *tag)
        }
    })
}

fn member(block: &Block) -> Member {
    Member {
        offset: block.offset,
        packed_size: u64::from(block.packed_size),
        size: u64::from(block.size),
        crc32: block.crc32,
        method: match block.method {
            0 => Method::Store,
            1 => Method::Deflate,
            2 => Method::Bzip2,
            3 => Method::EggAzo,
            4 => Method::EggLzma,
            _ => unreachable!("physical methods have already been admitted"),
        },
    }
}

struct SolidPayload {
    cache: Option<Vec<u8>>,
    credit: u64,
    derivations_left: usize,
}

impl SolidPayload {
    fn deliver(
        &mut self,
        payload: &mut MemberReader<'_>,
        group: &SolidStream,
        record: &Record,
        sink: &mut dyn DecodedSink,
        cancel: &Cancellation,
        password: Option<&str>,
    ) -> Result<(), DecodeError> {
        if record.directory {
            return Ok(());
        }
        let start = record.solid_offset;
        let end = start
            .checked_add(record.size)
            .filter(|end| *end <= group.size)
            .ok_or(DecodeError::Integrity)?;
        if self.cache.is_none() {
            let mut blocks = Vec::new();
            blocks
                .try_reserve_exact(group.blocks.len())
                .map_err(|_| DecodeError::Limit)?;
            blocks.extend(group.blocks.iter().map(member));
            if record.encrypted || group.size > SOLID_CACHE_BYTES {
                let mut output = SolidOutput {
                    host: sink,
                    collected: None,
                    wanted: start..end,
                    position: 0,
                };
                if !record.encrypted {
                    return payload.decode_solid(&blocks, &mut output, cancel);
                }
                let password = password.ok_or(DecodeError::PasswordRequired)?;
                let mut ciphers = Vec::new();
                ciphers
                    .try_reserve_exact(group.portions.len())
                    .map_err(|_| DecodeError::Limit)?;
                for portion in &group.portions {
                    cancel.check().map_err(scan_error)?;
                    let cipher = if let Some(profile) = &portion.encryption {
                        self.derivations_left = self
                            .derivations_left
                            .checked_sub(1)
                            .ok_or(DecodeError::Limit)?;
                        Some(open_cipher(profile, password)?)
                    } else {
                        None
                    };
                    ciphers.push(SolidCipher {
                        blocks: portion.blocks,
                        cipher,
                    });
                }
                return payload.decode_solid_encrypted(&blocks, &mut output, cancel, ciphers);
            }
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(group.size as usize)
                .map_err(|_| DecodeError::Limit)?;
            let mut output = SolidOutput {
                host: sink,
                collected: Some(&mut bytes),
                wanted: 0..group.size,
                position: 0,
            };
            payload.decode_solid(&blocks, &mut output, cancel)?;
            if bytes.len() as u64 != group.size {
                return Err(DecodeError::Integrity);
            }
            self.credit = group.size;
            self.cache = Some(bytes);
        }
        let bytes =
            &self.cache.as_ref().ok_or(DecodeError::Integrity)?[start as usize..end as usize];
        for chunk in bytes.chunks(8192) {
            cancel.check().map_err(scan_error)?;
            if self.credit >= chunk.len() as u64 {
                sink.write_precharged_chunk(chunk)?;
                self.credit -= chunk.len() as u64;
            } else {
                sink.write_chunk(chunk)?;
            }
        }
        Ok(())
    }
}

struct SolidOutput<'a> {
    host: &'a mut dyn DecodedSink,
    collected: Option<&'a mut Vec<u8>>,
    wanted: Range<u64>,
    position: u64,
}

impl DecodedSink for SolidOutput<'_> {
    fn write_chunk(&mut self, data: &[u8]) -> Result<(), DecodeError> {
        self.host.charge_skipped(data.len() as u64)?;
        if let Some(bytes) = &mut self.collected {
            bytes.extend_from_slice(data);
        } else {
            let limit = self.position + data.len() as u64;
            let start = self.wanted.start.max(self.position);
            let end = self.wanted.end.min(limit);
            if start < end {
                self.host.write_precharged_chunk(
                    &data[(start - self.position) as usize..(end - self.position) as usize],
                )?;
            }
        }
        self.position += data.len() as u64;
        Ok(())
    }

    fn charge_auxiliary(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.host.charge_auxiliary(bytes)
    }
}
