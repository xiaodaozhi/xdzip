//! Internal format contracts. Payload adapters receive input and a host-owned sink, never paths.
pub mod encode;
#[cfg(test)]
mod host_services_tests;
pub mod names;
pub mod payload;
pub mod registry;
/// Bounded signature hints shared by inspection and compression policy.
pub mod signature;
pub mod time;
use std::io::{Read, Seek};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use xdzip_domain::identity::EntryId;

/// Seekable input supplied by the host; codecs do not open arbitrary paths.
pub trait ReadSource: Read + Seek {
    /// Mapping from global entry ordinals to bounded WIM worker pages.
    fn wim_pages(&self) -> &[WimPage] {
        &[]
    }
    /// A leading zero requests a bounded page [0, image, skip, mode].
    /// Mode 1 includes the root in catalog order. Modes 0 and 2..=257
    /// exclude it in breadth-first order, with 0 for all levels or depth + 1.
    /// For interactive multi-image WIMs, publish roots first, then these
    /// one-based images in order. None requests the complete original catalog.
    fn wim_images(&self) -> Option<&[u32]> {
        None
    }
    /// Host-selected charset for unlabelled filenames in this immutable archive session.
    fn filename_encoding(&self) -> Option<&'static str> {
        None
    }

    /// Optional host basename for a stream's virtual row or a fully validated
    /// zero-only TAR/ordinary-file ambiguity. Never path access or output authority.
    fn source_name_hint(&self) -> Option<&str> {
        None
    }
    /// Optional host OEM-to-ANSI round trip for a complete NUL-terminated
    /// UTF16 buffer. The returned count excludes NUL. Neither slice is retained.
    fn oem_to_ansi_wide(
        &self,
        _input: &[u16],
        _output: &mut [u16],
    ) -> Result<Option<usize>, ScanError> {
        Ok(None)
    }
    /// Optional host ANSI encoding for NUL-terminated UTF16. Output capacity
    /// and subsequent password truncation remain the caller's responsibility.
    fn wide_to_ansi(&self, _input: &[u16], _output: &mut [u8]) -> Result<Option<usize>, ScanError> {
        Ok(None)
    }
    /// Optional local C encoding for NUL-terminated scalar-width wide units.
    /// An encoding failure preserves the converted prefix, matching the legacy
    /// host policy. The returned byte count excludes the terminating NUL.
    fn wide_to_local_prefix(
        &self,
        _input: &[u32],
        _output: &mut [u8],
    ) -> Result<Option<usize>, ScanError> {
        Ok(None)
    }
    /// Project an absolute timestamp using this host's calendar policy.
    /// The portable default is UTC. Product workers override it with the OS's
    /// date-specific local rules; failed projections return None, never garbage.
    fn local_calendar(
        &self,
        timestamp: time::Timestamp,
    ) -> Result<Option<time::Calendar>, ScanError> {
        Ok(time::utc_calendar(timestamp))
    }
    /// Authorized physical volume lengths. RAR volumes retain their own boundaries.
    fn volume_lengths(&self) -> Option<&[u64]> {
        None
    }
    /// Frozen CAB header names in the same order as authorized physical volumes.
    /// Names identify already admitted streams and never grant pathname access.
    fn volume_names(&self) -> Option<&[Vec<u8>]> {
        None
    }
}
impl ReadSource for std::fs::File {}
impl<T: AsRef<[u8]>> ReadSource for std::io::Cursor<T> {}

/// Cooperative control shared between the GUI and its single read worker.
#[derive(Default)]
pub struct Cancellation(AtomicBool);
impl Cancellation {
    /// Idempotent, lock-free request. Does not interrupt a blocked OS read.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    /// Check at record boundaries and before each input read.
    pub fn check(&self) -> Result<(), ScanError> {
        if self.0.load(Ordering::Relaxed) {
            Err(ScanError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Default record/task admission; streaming ZIP indexing has a separate larger bound.
pub const MAX_ENTRIES: usize = 100_000;

/// One WIM image may require multiple private worker requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WimPage {
    /// Global zero-based starting ordinal.
    pub start: usize,
    /// Verified row count in this page.
    pub count: usize,
    /// Empty for roots, otherwise a bounded one-image worker request.
    pub request: Option<[u32; 4]>,
}

/// EGG entry composed of blocks with different on-disk compression methods.
pub const EGG_MIXED_METHOD: u16 = 256;

/// Streaming ZIP metadata admission. Write/task limits remain independent.
pub const MAX_INDEX_ENTRIES: usize = 1_000_000;

/// Image catalogs page through the worker. Limit the resident offset table to
/// 64 MiB independently of the on-disk metadata and sort budgets.
pub const MAX_IMAGE_ENTRIES: usize = (64 << 20) / std::mem::size_of::<u64>();
/// WIM shares the resident offset budget with paged virtual disks.
pub const MAX_WIM_ENTRIES: usize = MAX_IMAGE_ENTRIES;
/// Maximum number of streams in a native worker request.
pub const MAX_DISK_LAYERS: usize = 1024;

/// Bounded M2 metadata admission; sizes never grant payload decode capability.
#[derive(Clone, Copy)]
pub struct ScanLimits {
    /// Maximum physical records, including duplicates and directories.
    pub entries: usize,
    /// Maximum bytes in one raw filename.
    pub name_bytes: usize,
    /// Aggregate raw filename allocation budget.
    pub total_name_bytes: usize,
    /// Aggregate decoded and escaped display-name allocation budget.
    pub display_name_bytes: usize,
    /// Total input bytes read, including repeated reads and the end-record search.
    pub read_bytes: u64,
}
impl ScanLimits {
    /// Image catalogs have a separate bounded scan budget. Write and selection limits stay unchanged.
    pub fn for_catalog(format: Format) -> Self {
        match format {
            Format::Wim | Format::Vhd | Format::Vhdx | Format::Gho => Self {
                entries: 250_000,
                total_name_bytes: 48 << 20,
                display_name_bytes: 48 << 20,
                // MFT pages and other disk metadata are read incrementally.
                // This is an I/O ceiling, never a single allocation.
                read_bytes: if format == Format::Wim {
                    512 << 20
                } else {
                    8 << 30
                },
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}
impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            entries: MAX_ENTRIES,
            name_bytes: 4096,
            total_name_bytes: 16 * 1024 * 1024,
            display_name_bytes: 16 * 1024 * 1024,
            read_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Container capability selected from source bytes, never a filename hint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    /// ZIP container.
    Zip,
    /// Uncompressed TAR container.
    Tar,
    /// One GZIP filter around TAR.
    TarGzip,
    /// One ordinary file compressed with RFC 1952 GZIP.
    Gzip,
    /// One ordinary file, optionally concatenated, in BZip2 streams.
    Bzip2,
    /// TAR behind a BZip2 filter, read only.
    TarBzip2,
    /// One LZMA Alone stream, with structural validation but no checksum.
    Lzma,
    /// TAR behind LZMA Alone, read only.
    TarLzma,
    /// One ordinary file in Lzip v1 members.
    Lzip,
    /// TAR behind Lzip v1, read only.
    TarLzip,
    /// One XZ stream file, including concatenated streams.
    Xz,
    /// TAR over XZ, including TXZ naming.
    TarXz,
    /// One ordinary file in standard LZ4 frames.
    Lz4,
    /// TAR behind standard LZ4 frames.
    TarLz4,
    /// One ordinary file in standard Zstandard frames.
    Zstd,
    /// TAR behind standard Zstandard frames, including TZST naming.
    TarZstd,
    /// Debian common-ar envelope with raw members and nested control/data TAR views.
    Deb,
    /// Electron ASAR tree with uncompressed stored ranges and optional SHA-256.
    Asar,
    /// LHA/LZH sequential members, including admitted historical LArc methods.
    Lha,
    /// PMarc members with admitted PM0/PM1/PM2 methods and bounded CP/M framing.
    Pma,
    /// ARJ physical members with admitted Store and methods 1 through 4.
    Arj,
    /// Sequential ARC regular files with admitted methods 1 through 9.
    Arc,
    /// Sequential BlakHole regular files with the independently confirmed raw Deflate profile.
    Bh,
    /// ALZ ordinary single-volume members with Store and raw Deflate methods.
    Alz,
    /// EGG ordinary non-solid members with Store and raw Deflate methods.
    Egg,
    /// Traditional UU/UUE and begin-base64 envelopes, including mixed UU/XX members.
    Uu,
    /// XX-encoded text envelopes containing only the XX alphabet.
    Xxe,
    /// One ordinary file in the historical Unix compress LZW profile.
    Compress,
    /// TAR behind Unix compress, including TAZ naming.
    TarCompress,
    /// Password-admitted AES Crypt v0-v3 single-file envelope, read only.
    AesCrypt,
    /// One ordinary RFC 7932 Brotli stream, read only and without a checksum.
    Brotli,
    /// TAR behind an ordinary Brotli stream, read only.
    TarBrotli,
    /// Independent Rust 7z behind the isolated codec worker.
    SevenZip,
    /// Independent Rust RAR read-only backend in the isolated codec worker.
    Rar,
    /// Microsoft Cabinet, read only through the isolated format worker.
    Cab,
    /// Microsoft Compound File containers, including MSI metadata streams, read only.
    Compound,
    /// ISO9660/Joliet creation and ISO9660/Joliet/Rock Ridge reading.
    Iso,
    /// UDF optical images, read only; preferred for hybrid images.
    Udf,
    /// Ghost sector image, read only.
    Gho,
    /// Read-only VHDX image in the isolated worker.
    Vhdx,
    /// Read-only VHD image in the isolated worker.
    Vhd,
    /// Read-only WIM image in the isolated worker.
    Wim,
    /// Read-only PEA 1.x archives with PCOMPRESS0–3 and optional integrity controls.
    Pea,
    /// NSIS executable installers read as static archive data.
    Nsis,
}
impl Format {
    /// Stable user-visible capability label.
    pub fn label(self) -> &'static str {
        self.descriptor().label
    }
}

/// Optional container metadata. Declared fields do not verify content.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntryDetails {
    /// Validated layout fingerprint when one logical entry spans multiple physical records.
    pub layout_digest: Option<Arc<[u8; 32]>>,
    /// Identified encryption algorithm, if the container exposes it.
    pub encryption: Option<String>,
    /// Compression method inside an encryption envelope whose marker is stored in `Entry::method`.
    pub effective_method: Option<u16>,
    /// A format-specific reason why this record cannot deliver its payload.
    pub rejection: Option<EntryRejection>,
    /// A regular file whose stored data omits zero-filled ranges.
    pub sparse: bool,
    /// This record shares its encoded stream with other records.
    pub shared_packed_data: bool,
    /// Link target stored in archive metadata, with no filesystem authority.
    pub link_target: Option<Vec<u8>>,
    /// Archive-root-relative TAR hard-link name. Supported entries copy archived data.
    pub hard_link_target: Option<Vec<u8>>,
    /// Declared CRC and its bit width; zero is a valid checksum.
    pub crc: Option<(u32, u8)>,
    /// Container-specific declared attributes, with no output authority.
    pub attributes: Option<String>,
    /// Raw per-entry comment bytes, decoded only for display.
    pub comment: Vec<u8>,
    /// Whether the comment is explicitly declared UTF-8.
    pub comment_utf8: bool,
    /// Optional source range for bounded, lazy comment lookup; display only.
    pub comment_region: Option<(u64, u64)>,
    /// The displayed comment is intentionally shortened.
    pub comment_truncated: bool,
}

/// A known reason for rejecting an entry before requesting a password or output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryRejection {
    /// The payload's compression method or method-specific profile is unavailable.
    Method,
    /// The encryption envelope is unavailable.
    Encryption,
    /// The declared filesystem object has no admitted extraction behavior.
    Object,
    /// The record contains inconsistent format metadata.
    Integrity,
}

/// Render known DOS-shaped flags as directory/archive, system, hidden, read-only.
/// The value is advisory and never applied to extracted objects.
pub fn display_dos_attributes(directory: bool, flags: u32) -> String {
    let mut out = String::with_capacity(5);
    let is_directory = directory || flags & 0x10 != 0;
    if is_directory {
        out.push('D');
    }
    if flags & 0x20 != 0 {
        out.push('A');
    } else if !is_directory {
        out.push('_');
    }
    for (mask, letter) in [(0x04, 'S'), (0x02, 'H'), (0x01, 'R')] {
        out.push(if flags & mask != 0 { letter } else { '_' });
    }
    out
}

/// Render directory and read-only status from an explicitly supplied POSIX mode.
pub fn display_posix_attributes(directory: bool, mode: u32) -> String {
    display_dos_attributes(directory, u32::from(mode & 0o222 == 0))
}

#[cfg(test)]
mod property_display_tests {
    use super::*;

    #[test]
    fn compact_attributes_preserve_flags_and_pad_short_values() {
        assert_eq!(display_dos_attributes(false, 0), "____");
        assert_eq!(display_dos_attributes(true, 0), "D___");
        assert_eq!(display_dos_attributes(false, 0x20), "A___");
        assert_eq!(display_dos_attributes(false, 0x21), "A__R");
        assert_eq!(display_dos_attributes(false, 0x27), "ASHR");
        assert_eq!(display_dos_attributes(true, 0x27), "DASHR");
        assert_eq!(display_posix_attributes(false, 0o444), "___R");
        assert_eq!(display_posix_attributes(true, 0o755), "D___");
    }
}

/// Owned metadata of a physical record. Declared sizes are not verified payload sizes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    /// Actual container capability; packed sizes are unknown for TAR.GZ records.
    pub format: Format,
    /// Stable within this immutable scan, independent of the name and view row.
    pub id: EntryId,
    /// Container-resolved filename bytes before output validation. TAR strips leading ./ only.
    pub raw_name: Vec<u8>,
    /// Decoded UTF-8 spelling when it differs from, or declares an encoding for, raw bytes.
    /// Output still requires portable-path validation and destination authorization.
    pub decoded_name: Option<String>,
    /// How the immutable effective name was resolved; not a confidence guarantee.
    pub name_encoding: names::NameEncoding,
    /// Safe text only; never a filesystem output path.
    pub display_name: String,
    /// Directory marker from metadata; no filesystem object is created.
    pub directory: bool,
    /// Declared symbolic/hard link. Only ZIP symbolic links have an extraction policy.
    pub link: bool,
    /// Raw Unix mode for ZIP Unix creators; zero for other creators/formats. Never applied directly.
    pub unix_mode: u32,
    /// Declared uncompressed bytes, meaningful only when size_known is true.
    /// Unknown sizes use zero with an explicit false flag, never a sentinel.
    pub size: u64,
    /// The container supplied a reliable uncompressed size for this record.
    pub size_known: bool,
    /// Raw declared compressed bytes.
    pub packed_size: u64,
    /// ZIP method or RAR unpack version; 7z uses zero when no exact method is exposed.
    /// Use payload_supported for decoding admission, never generic ZIP number checks.
    pub method: u16,
    /// DOS-shaped date/time bits. ZIP uses local time, TAR uses UTC; zero is unavailable.
    pub modified_dos: u32,
    /// Content encryption flag. Encrypted headers require a secret before browsing.
    pub encrypted: bool,
    /// Supported password profile from container metadata, not payload authentication.
    pub password_supported: bool,
    /// Suspicious/unresolved name or unsupported special record; never safe-to-extract approval.
    pub warning: bool,
    /// Optional declared properties, independent of extraction admission.
    pub details: EntryDetails,
}

impl Entry {
    /// Whether a record has its own declared packed span. Filtered TAR children
    /// share a stream; DEB's raw ar members still have exact stored sizes.
    pub fn packed_size_known(&self) -> bool {
        let descriptor = self.format.descriptor();
        !(self.details.shared_packed_data
            || matches!(
                self.format,
                Format::Cab | Format::Wim | Format::Gho | Format::Vhd | Format::Vhdx
            )
            || descriptor.container == "tar" && !descriptor.filters.is_empty()
            || self.format == Format::Deb && self.method != 0)
    }
    /// Effective archive-relative name. Never use escaped display text as a path.
    pub fn name_bytes(&self) -> &[u8] {
        self.decoded_name
            .as_ref()
            .map_or(self.raw_name.as_slice(), |name| name.as_bytes())
    }
    /// Container-specific payload admission; ZIP method numbers never describe other containers.
    pub fn payload_supported(&self) -> bool {
        if !self.size_known || self.details.rejection.is_some() {
            return false;
        }
        if self.details.link_target.is_some() {
            return self.link && !self.warning && self.format.descriptor().container == "tar";
        }
        match self.format {
            Format::Zip => {
                if self.encrypted {
                    self.password_supported
                } else {
                    matches!(self.method, 0..=6 | 8..=10 | 12 | 14 | 20 | 93..=98)
                }
            }
            Format::Tar
            | Format::TarGzip
            | Format::Gzip
            | Format::Bzip2
            | Format::TarBzip2
            | Format::Lzma
            | Format::TarLzma
            | Format::Lzip
            | Format::TarLzip
            | Format::Xz
            | Format::TarXz
            | Format::Lz4
            | Format::TarLz4
            | Format::Zstd
            | Format::TarZstd
            | Format::Deb
            | Format::Asar
            | Format::Uu
            | Format::Xxe
            | Format::Compress
            | Format::TarCompress => !self.warning && !self.link,
            Format::Brotli | Format::TarBrotli => !self.warning && !self.link,
            Format::Lha => {
                !self.warning && !self.link && !self.encrypted && matches!(self.method, 0..=10)
            }
            Format::Pma => {
                !self.warning && !self.link && !self.encrypted && matches!(self.method, 0..=2)
            }
            Format::Arj => {
                !self.warning
                    && !self.link
                    && (!self.encrypted || self.password_supported)
                    && matches!(self.method, 0..=4)
            }
            Format::Arc => {
                !self.warning && !self.link && !self.encrypted && matches!(self.method, 1..=9)
            }
            Format::Bh => !self.warning && !self.link && !self.encrypted && self.method == 8,
            Format::Alz => {
                !self.warning
                    && !self.link
                    && (!self.encrypted || self.password_supported)
                    && matches!(self.method, 0..=2)
            }
            Format::Egg => {
                !self.warning
                    && !self.link
                    && (!self.encrypted || self.password_supported)
                    && matches!(self.method, 0..=4 | EGG_MIXED_METHOD)
            }
            Format::Nsis => !self.warning && !self.link && !self.encrypted,
            Format::AesCrypt
            | Format::SevenZip
            | Format::Rar
            | Format::Cab
            | Format::Compound
            | Format::Iso
            | Format::Udf
            | Format::Wim
            | Format::Vhd
            | Format::Vhdx
            | Format::Gho
            | Format::Pea => {
                !self.warning && !self.link && (!self.encrypted || self.password_supported)
            }
        }
    }
    /// Charge every owned metadata allocation, including raw names and comments.
    pub fn metadata_capacity(&self) -> usize {
        self.raw_name.capacity()
            + self.display_name.capacity()
            + self.decoded_name.as_ref().map_or(0, String::capacity)
            + self.details.encryption.as_ref().map_or(0, String::capacity)
            + self.details.attributes.as_ref().map_or(0, String::capacity)
            + self.details.comment.capacity()
            + self.details.link_target.as_ref().map_or(0, Vec::capacity)
            + self
                .details
                .layout_digest
                .as_ref()
                .map_or(0, |digest| digest.len())
    }
}

/// Stable failures without source paths or archive-supplied messages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanError {
    /// Source cannot be read or is not a regular file.
    Io,
    /// Invalid or inconsistent archive metadata.
    Invalid,
    /// Archive feature not admitted by the host (e.g. an unsupported volume layout).
    Unsupported,
    /// A resource admission limit was reached.
    Limit,
    /// Cooperative cancellation was observed.
    Cancelled,
    /// File size or modification time changed during the scan.
    SourceChanged,
    /// Admission requires a secret before metadata can be published.
    PasswordRequired,
    /// A header password verifier rejected the provided secret.
    WrongPassword,
    /// An encrypted header failed without a verifier distinguishing its password from corruption.
    PasswordOrIntegrity,
    /// One or more required adjacent archive volumes are absent.
    MissingVolume,
}
impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Io => "source_io",
            Self::Invalid => "invalid_archive",
            Self::Unsupported => "unsupported_feature",
            Self::Limit => "resource_limit",
            Self::Cancelled => "cancelled",
            Self::SourceChanged => "source_changed",
            Self::MissingVolume => "missing_volume",
            Self::PasswordRequired => "password_required",
            Self::WrongPassword => "wrong_password",
            Self::PasswordOrIntegrity => "password_or_integrity",
        })
    }
}
impl std::error::Error for ScanError {}
impl ScanError {
    /// Preserve a host adapter's typed failure, without treating bare I/O kinds as codec errors.
    pub fn from_source_error(error: &std::io::Error) -> Self {
        error
            .get_ref()
            .and_then(|error| error.downcast_ref::<Self>())
            .copied()
            .unwrap_or(Self::Io)
    }
}

/// Internal source extension point; future extraction will use a separate host-owned sink.
pub trait MetadataCodec {
    /// Scan completely or return an error. Never return partial rows as a successful index.
    fn scan(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
    ) -> Result<Vec<Entry>, ScanError>;
    /// Scan password-dependent metadata with a borrowed, host-owned secret.
    fn scan_with_password(
        &self,
        source: &mut dyn ReadSource,
        control: &Cancellation,
        limits: ScanLimits,
        _password: Option<&str>,
    ) -> Result<Vec<Entry>, ScanError> {
        self.scan(source, control, limits)
    }
}
