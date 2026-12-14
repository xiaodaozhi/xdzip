use crate::{Index, header::Encryption, inspect};
use xdzip_codec_api::{
    Cancellation, ReadSource, ScanLimits,
    payload::{DecodeError, DecodedSink},
};
use xdzip_codec_deflate_member::{Member, MemberCipher, MemberReader, Method, scan_error};
use xdzip_crypto::{winzip_aes::AuthenticatedCtr, zip_crypto::ZipCrypto};

/// One frozen EGG container instance with cumulative input, work and output budgets.
pub struct Reader<'a> {
    index: Index,
    payload: MemberReader<'a>,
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
        Ok(Self { index, payload })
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
                Some(match profile {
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
                        let cipher =
                            open(*strength, password, &salt[..strength.salt_len()], *verifier)
                                .map_err(|_| DecodeError::Integrity)?
                                .ok_or(DecodeError::WrongPassword)?;
                        MemberCipher::Authenticated(Box::new(cipher), *tag)
                    }
                })
            } else {
                None
            };
            Ok((record, cipher))
        })();
        match result {
            Ok((record, cipher)) => self.payload.decode_encrypted_blocks(
                Ok(record.blocks.iter().map(|block| Member {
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
                })),
                sink,
                cancel,
                cipher,
            ),
            Err(error) => self.payload.decode(Err(error), sink, cancel),
        }
    }
}
