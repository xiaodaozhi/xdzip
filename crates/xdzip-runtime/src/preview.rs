//! Authenticated in-memory previews. No temporary file or external application.
use crate::{Archive, extraction::Password};
use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom};
use std::rc::Rc;
use xdzip_codec_api::payload::{DecodeError, DecodedSink};
use xdzip_codec_api::{Cancellation, ReadSource, ScanError};

/// Maximum complete text content, before UTF decoding.
pub const TEXT_BYTES: usize = 256 * 1024;
/// Maximum complete encoded image content. Rendering has a separate pixel budget.
pub const IMAGE_BYTES: usize = 16 * 1024 * 1024;
const WORK_BYTES: u64 = 64 * 1024 * 1024;
const EXTENDED_WORK_BYTES: u64 = 512 * 1024 * 1024;

/// Automatic selection and explicitly requested sequential reads have separate ceilings.
#[derive(Clone, Copy, Default)]
pub enum Mode {
    /// Bounded read started when the selection settles.
    #[default]
    Automatic,
    /// Explicitly requested read of a format that may require sequential reconstruction.
    Extended,
}

fn can_extend(format: xdzip_codec_api::Format) -> bool {
    use xdzip_codec_api::Format;
    matches!(format, Format::SevenZip | Format::Rar | Format::Cab)
        || (format != Format::Tar && format.descriptor().container == "tar")
}

/// Complete verified content, with the source session and physical identity.
pub struct Content {
    /// Immutable source session.
    pub session: u64,
    /// Physical identity, independent of display order.
    pub entry: u64,
    /// 1 is text, 2..12 are images, 13 is a font and 14 carries parsed media metadata.
    pub kind: u8,
    /// Bounded bytes. Text is never interpreted as markup.
    pub bytes: Vec<u8>,
}
impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Content")
            .field("session", &self.session)
            .field("entry", &self.entry)
            .field("kind", &self.kind)
            .field("byte_count", &self.bytes.len())
            .finish()
    }
}
struct Prefix(zeroize::Zeroizing<Vec<u8>>, u64);
impl DecodedSink for Prefix {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        let count = bytes.len().min(512 - self.0.len());
        self.0.extend_from_slice(&bytes[..count]);
        if self.0.len() == 512 {
            Err(DecodeError::Limit)
        } else {
            Ok(())
        }
    }
    fn charge_skipped(&mut self, n: u64) -> Result<(), DecodeError> {
        self.1 = self.1.saturating_add(n);
        if self.1 > 4 << 20 {
            Err(DecodeError::Limit)
        } else {
            Ok(())
        }
    }
    fn charge_auxiliary(&mut self, n: u64) -> Result<(), DecodeError> {
        self.charge_skipped(n)
    }
}
struct Sink {
    bytes: zeroize::Zeroizing<Vec<u8>>,
    limit: usize,
    work: u64,
    work_limit: u64,
    precharged: u64,
    auxiliary: u64,
    failure: Option<&'static str>,
}
impl Sink {
    fn charge_work(&mut self, bytes: u64) -> Result<(), DecodeError> {
        let Some(work) = self
            .work
            .checked_add(bytes)
            .filter(|n| *n <= self.work_limit)
        else {
            self.failure = Some("preview_work_limit");
            return Err(DecodeError::Limit);
        };
        self.work = work;
        Ok(())
    }

    fn append(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        if self
            .bytes
            .len()
            .checked_add(bytes.len())
            .is_none_or(|n| n > self.limit)
        {
            self.failure = Some("preview_limit");
            return Err(DecodeError::Limit);
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}
impl DecodedSink for Sink {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.charge_work(bytes.len() as u64)?;
        self.append(bytes)
    }
    fn charge_skipped(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.charge_work(bytes)?;
        // Only work already admitted by this request can fund an exempt write.
        self.precharged += bytes;
        Ok(())
    }
    fn write_precharged_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.precharged = self
            .precharged
            .checked_sub(bytes.len() as u64)
            .ok_or(DecodeError::Integrity)?;
        self.append(bytes)
    }
    fn charge_auxiliary(&mut self, bytes: u64) -> Result<(), DecodeError> {
        let Some(amount) = self
            .auxiliary
            .checked_add(bytes)
            .filter(|n| *n <= 256 * 1024 * 1024)
        else {
            self.failure = Some("preview_backend_limit");
            return Err(DecodeError::Limit);
        };
        self.auxiliary = amount;
        Ok(())
    }
}
struct Source<'a> {
    source: &'a mut dyn ReadSource,
    remaining: u64,
    budget: Option<&'a Cell<u64>>,
    control: &'a Cancellation,
    exhausted: &'a Cell<bool>,
}
impl Read for Source<'_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        self.control.check().map_err(io::Error::other)?;
        if self.remaining == 0 && !output.is_empty() {
            self.exhausted.set(true);
            return Err(io::Error::other(ScanError::Limit));
        }
        let len = output.len().min(self.remaining as usize);
        let count = self.source.read(&mut output[..len])?;
        self.remaining -= count as u64;
        if let Some(budget) = self.budget {
            budget.set(budget.get().saturating_sub(count as u64));
        }
        Ok(count)
    }
}
impl Seek for Source<'_> {
    fn seek(&mut self, at: SeekFrom) -> io::Result<u64> {
        self.control.check().map_err(io::Error::other)?;
        self.source.seek(at)
    }
}
impl ReadSource for Source<'_> {
    fn source_name_hint(&self) -> Option<&str> {
        self.source.source_name_hint()
    }
    fn wim_pages(&self) -> &[xdzip_codec_api::WimPage] {
        xdzip_codec_api::ReadSource::wim_pages(self.source)
    }
    fn wim_images(&self) -> Option<&[u32]> {
        xdzip_codec_api::ReadSource::wim_images(self.source)
    }
    fn volume_lengths(&self) -> Option<&[u64]> {
        self.source.volume_lengths()
    }
    fn volume_names(&self) -> Option<&[Vec<u8>]> {
        self.source.volume_names()
    }
    fn local_calendar(
        &self,
        t: xdzip_codec_api::time::Timestamp,
    ) -> Result<Option<xdzip_codec_api::time::Calendar>, ScanError> {
        self.source.local_calendar(t)
    }
    fn oem_to_ansi_wide(&self, i: &[u16], o: &mut [u16]) -> Result<Option<usize>, ScanError> {
        self.source.oem_to_ansi_wide(i, o)
    }
    fn wide_to_ansi(&self, i: &[u16], o: &mut [u8]) -> Result<Option<usize>, ScanError> {
        self.source.wide_to_ansi(i, o)
    }
    fn wide_to_local_prefix(&self, i: &[u32], o: &mut [u8]) -> Result<Option<usize>, ScanError> {
        self.source.wide_to_local_prefix(i, o)
    }
}
#[path = "preview_media.rs"]
mod media;

fn profile(name: &str) -> Option<(u8, usize)> {
    if crate::editor::is_text_name(name) {
        return Some((1, TEXT_BYTES));
    }
    let extension = name.rsplit('.').next()?.to_ascii_lowercase();
    match extension.as_str() {
        "ttf" | "otf" => Some((13, IMAGE_BYTES)),
        "wav" | "flac" | "mp3" | "mp4" | "m4v" | "m4a" | "mov" => Some((14, 64 << 20)),
        "png" => Some((2, IMAGE_BYTES)),
        "jpg" | "jpeg" | "jfif" | "jpe" => Some((3, IMAGE_BYTES)),
        "gif" => Some((4, IMAGE_BYTES)),
        "bmp" => Some((5, IMAGE_BYTES)),
        "ico" | "cur" => Some((6, IMAGE_BYTES)),
        "webp" => Some((7, IMAGE_BYTES)),
        "tif" | "tiff" => Some((8, IMAGE_BYTES)),
        "tga" => Some((9, IMAGE_BYTES)),
        "icns" => Some((10, IMAGE_BYTES)),
        "svg" => Some((11, IMAGE_BYTES)),
        "heic" | "heif" if cfg!(target_os = "macos") => Some((12, IMAGE_BYTES)),
        _ => None,
    }
}
/// Check the preview format allowlist without accessing the archive or its payload.
pub fn supports_name(name: &str) -> bool {
    profile(name).is_some_and(|(kind, _)| kind <= 12)
}
/// Inspector-only formats must not enter the image sequence or text editor.
pub fn inspector_kind(name: &str) -> u8 {
    profile(name).map_or(0, |(kind, _)| kind)
}

/// Decoder profile for an archive image, independent of the inspector's text list.
pub fn viewer_image_kind(name: &str) -> u8 {
    profile(name).map_or(
        0,
        |(kind, _)| if (2..=12).contains(&kind) { kind } else { 0 },
    )
}

#[path = "preview_exif.rs"]
mod exif;
pub use exif::jpeg_metadata;

/// Validate the encoded image before passing it to the fixed decoder process.
pub fn valid_viewer_image(kind: u8, bytes: &[u8]) -> bool {
    (2..=12).contains(&kind)
        && !bytes.is_empty()
        && bytes.len() <= IMAGE_BYTES
        && image_dimensions(kind, bytes).is_ok()
}
fn text(name: &str, bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    if crate::editor::has_binary_header(bytes) {
        return Err("preview_unsupported");
    }
    let text = crate::editor::decode_text(name, bytes).ok_or("preview_encoding")?;
    if text.len() > TEXT_BYTES {
        return Err("preview_limit");
    }
    Ok(text.into_owned().into_bytes())
}

pub(crate) fn text_with_limit(bytes: &[u8], limit: usize) -> Result<Vec<u8>, &'static str> {
    let text = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if !bytes.len().is_multiple_of(2) {
            return Err("preview_encoding");
        }
        let little = bytes[0] == 0xff;
        let units = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&units).map_err(|_| "preview_encoding")?
    } else {
        std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
            .map_err(|_| "preview_encoding")?
            .to_owned()
    };
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("preview_encoding");
    }
    if text.len() > limit {
        return Err("preview_limit");
    }
    Ok(text.into_bytes())
}
fn image_dimensions(kind: u8, bytes: &[u8]) -> Result<(), &'static str> {
    if kind > 3 {
        let valid = match kind {
            4 => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
            5 => bytes.starts_with(b"BM"),
            6 => bytes.starts_with(&[0, 0, 1, 0]) || bytes.starts_with(&[0, 0, 2, 0]),
            7 => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
            8 => [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"]
                .iter()
                .any(|s| bytes.starts_with(*s)),
            9 => bytes.len() >= 18 && bytes[2] == 2,
            10 => bytes.starts_with(b"icns"),
            // XML structure, resources and complexity are checked before SVG rendering.
            11 => std::str::from_utf8(bytes).is_ok(),
            12 if cfg!(target_os = "macos") => {
                // HEIF admission never permits an AVIF/AVIS brand, even under a renamed suffix.
                if bytes.get(4..8) != Some(b"ftyp") || bytes.len() < 16 {
                    false
                } else {
                    let length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
                    length >= 16
                        && length <= bytes.len()
                        && length <= 4096
                        && (length - 16).is_multiple_of(4)
                        && !bytes[8..length]
                            .windows(4)
                            .any(|b| matches!(b, b"avif" | b"avis"))
                        && std::iter::once(&bytes[8..12])
                            .chain(
                                bytes[16..length]
                                    .as_chunks::<4>()
                                    .0
                                    .iter()
                                    .map(|b| b.as_slice()),
                            )
                            .any(|b| {
                                matches!(
                                    b,
                                    b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
                                )
                            })
                }
            }
            _ => false,
        };
        return if valid {
            Ok(())
        } else {
            Err("preview_unsupported")
        };
    }
    let (width, height) = if kind == 2 {
        if bytes.len() < 33 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
            return Err("preview_unsupported");
        }
        (
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
        )
    } else {
        if !bytes.starts_with(b"\xff\xd8") {
            return Err("preview_unsupported");
        }
        let mut at = 2;
        let mut size = None;
        while at < bytes.len() {
            if bytes[at] != 0xff {
                return Err("preview_unsupported");
            }
            while at < bytes.len() && bytes[at] == 0xff {
                at += 1;
            }
            let marker = *bytes.get(at).ok_or("preview_unsupported")?;
            at += 1;
            if matches!(marker, 0 | 0xd8..=0xda) {
                return Err("preview_unsupported");
            }
            if marker == 1 || (0xd0..=0xd7).contains(&marker) {
                continue;
            }
            let length = bytes
                .get(at..at + 2)
                .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
                .ok_or("preview_unsupported")?;
            if length < 2 || at.checked_add(length).is_none_or(|end| end > bytes.len()) {
                return Err("preview_unsupported");
            }
            if matches!(marker, 0xc0 | 0xc2) {
                if length < 8 || bytes[at + 2] != 8 {
                    return Err("preview_unsupported");
                }
                size = Some((
                    u32::from(u16::from_be_bytes([bytes[at + 5], bytes[at + 6]])),
                    u32::from(u16::from_be_bytes([bytes[at + 3], bytes[at + 4]])),
                ));
                break;
            }
            at += length;
        }
        size.ok_or("preview_unsupported")?
    };
    if width == 0
        || height == 0
        || width > 16384
        || height > 16384
        || u64::from(width) * u64::from(height) > 33_554_432
    {
        return Err("preview_image_limit");
    }
    Ok(())
}
impl Archive {
    /// Decode one supported regular file completely and verify authentication/integrity
    /// before returning bytes. Failure/cancellation drops private partial plaintext.
    pub fn preview(
        &self,
        id: u64,
        password: Option<&Password>,
        control: &Cancellation,
    ) -> Result<Content, &'static str> {
        self.preview_with_mode(id, password, control, Mode::Automatic)
    }

    /// Read one preview under its automatic or explicit sequential budget.
    pub fn preview_with_mode(
        &self,
        id: u64,
        password: Option<&Password>,
        control: &Cancellation,
        mode: Mode,
    ) -> Result<Content, &'static str> {
        self.preview_with_text_fallback(id, password, control, mode, false)
    }

    pub(crate) fn preview_with_text_fallback(
        &self,
        id: u64,
        password: Option<&Password>,
        control: &Cancellation,
        mode: Mode,
        text_fallback: bool,
    ) -> Result<Content, &'static str> {
        control.check().map_err(|_| "cancelled")?;
        let entry = self.entry(id).map_err(|_| "source_changed")?;
        let (kind, limit) = profile(&entry.display_name)
            .or_else(|| text_fallback.then_some((1, TEXT_BYTES)))
            .ok_or("preview_unsupported")?;
        let raw = self.read_verified(&entry, password, control, mode, limit, None)?;
        let bytes = if kind == 14 {
            media::inspect(&raw, control)?
        } else if kind == 13 {
            if !matches!(raw.get(..4), Some(b"OTTO" | b"\0\x01\0\0" | b"true")) {
                return Err("preview_unsupported");
            }
            raw.to_vec()
        } else if kind == 1 {
            text(&entry.display_name, &raw)?
        } else {
            image_dimensions(kind, &raw)?;
            raw.to_vec()
        };
        Ok(Content {
            session: self.key.session.get(),
            entry: id,
            kind,
            bytes,
        })
    }

    /// A comparison has no extension restrictions. Keep the preview's decoder,
    /// authentication, cancellation and read limits, including for solid streams.
    pub(crate) fn comparison_bytes(
        &self,
        id: u64,
        control: &Cancellation,
        limit: usize,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
        let entry = self.entry(id).map_err(|_| "source_changed")?;
        let mode = if can_extend(self.format) {
            Mode::Extended
        } else {
            Mode::Automatic
        };
        self.read_verified(&entry, None, control, mode, limit, None)
    }
    pub(crate) fn discovery_bytes(
        &self,
        entry: &xdzip_codec_api::Entry,
        control: &Cancellation,
        limit: usize,
        budget: &Cell<u64>,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
        self.read_verified(entry, None, control, Mode::Automatic, limit, Some(budget))
    }
    /// Unverified hints only. Never serve these bytes to a preview, export or
    /// integrity check. Encrypted streams require authentication and are skipped.
    pub(crate) fn inspection_prefix(
        &self,
        entry: &xdzip_codec_api::Entry,
        control: &Cancellation,
        budget: &Cell<u64>,
    ) -> Option<zeroize::Zeroizing<Vec<u8>>> {
        if entry.encrypted
            || entry.warning
            || entry.directory
            || entry.link
            || !entry.payload_supported()
            || crate::task_interaction::entry_rejection(entry).is_some()
        {
            return None;
        }
        let mut source = self.source.fork().ok()?;
        let mut bounded = Source {
            source: source.file(),
            remaining: budget.get().min(4 << 20),
            budget: Some(budget),
            control,
            exhausted: &Cell::new(false),
        };
        let mut decoder = if self.format == xdzip_codec_api::Format::Zip {
            xdzip_codec_zip::ZipCodec.open_selected_payload(
                &mut bounded,
                std::slice::from_ref(entry),
                control,
            )
        } else if let Some(tar) = xdzip_codec_tar::TarCodec::for_format(self.format) {
            tar.open_preview_payload(
                &mut bounded,
                &self.rows,
                control,
                Rc::new(Cell::new(4 << 20)),
            )
        } else {
            crate::formats::open_payload(self.format, &mut bounded, &self.rows, control, None)
        }
        .ok()?;
        let mut prefix = Prefix(zeroize::Zeroizing::new(Vec::new()), 0);
        let result = decoder.decode_with_password(entry, &mut prefix, control, None);
        if prefix.0.len() == 512 || result.is_ok() {
            Some(prefix.0)
        } else {
            None
        }
    }
    fn read_verified(
        &self,
        entry: &xdzip_codec_api::Entry,
        password: Option<&Password>,
        control: &Cancellation,
        mode: Mode,
        limit: usize,
        budget: Option<&Cell<u64>>,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
        if let Some(reason) = crate::task_interaction::entry_rejection(entry) {
            return Err(reason);
        }
        if entry.directory
            || entry.link
            || entry.warning
            || !entry.size_known
            || !entry.payload_supported()
        {
            return Err("preview_unsupported");
        }
        if entry.size > limit as u64 {
            return Err("preview_limit");
        }
        let sequential = can_extend(self.format);
        let extended = matches!(mode, Mode::Extended);
        if extended && !sequential {
            return Err("preview_unsupported");
        }
        let work_limit = if extended {
            EXTENDED_WORK_BYTES
        } else {
            WORK_BYTES
        };
        let tar_work = Rc::new(Cell::new(work_limit));
        let exhausted = Cell::new(false);
        let explain = |error, reason: Option<&'static str>| {
            if error != DecodeError::Limit {
                return crate::task_interaction::decoding(error);
            }
            if exhausted.get() {
                return "preview_read_limit";
            }
            if tar_work.get() == 0 || reason == Some("preview_work_limit") {
                return if sequential && !extended {
                    "preview_continue"
                } else {
                    "preview_work_limit"
                };
            }
            reason.unwrap_or("preview_backend_limit")
        };
        let mut source = self.source.fork().map_err(|_| "source_changed")?;
        let mut bounded = Source {
            source: source.file(),
            remaining: budget.map_or(u64::MAX, Cell::get).min(256 << 20),
            budget,
            control,
            exhausted: &exhausted,
        };
        let credential = password.or(self.password.as_ref());
        let secret = credential.map(Password::expose);
        let zip = self.format == xdzip_codec_api::Format::Zip;
        let mut decoder = if zip {
            xdzip_codec_zip::ZipCodec.open_selected_payload(
                &mut bounded,
                std::slice::from_ref(entry),
                control,
            )
        } else if let Some(tar) = xdzip_codec_tar::TarCodec::for_format(self.format) {
            tar.open_preview_payload(&mut bounded, &self.rows, control, Rc::clone(&tar_work))
        } else {
            crate::formats::open_payload(self.format, &mut bounded, &self.rows, control, credential)
        }
        .map_err(|error| explain(error, zip.then_some("preview_metadata_limit")))?;
        let mut sink = Sink {
            bytes: zeroize::Zeroizing::new(Vec::new()),
            limit,
            work: 0,
            work_limit,
            precharged: 0,
            auxiliary: 0,
            failure: None,
        };
        decoder
            .decode_with_password(entry, &mut sink, control, secret)
            .map_err(|error| explain(error, sink.failure))?;
        drop(decoder);
        control.check().map_err(|_| "cancelled")?;
        self.source.validate().map_err(|_| "source_changed")?;
        if sink.bytes.len() as u64 != entry.size {
            return Err("integrity_error");
        }
        Ok(sink.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_image_kinds_reject_foreign_formats_and_gate_heif_by_platform() {
        for (name, kind) in [
            ("owned.jfif", 3),
            ("owned.jpe", 3),
            ("owned.GIF", 4),
            ("owned.bmp", 5),
            ("owned.cur", 6),
            ("owned.webp", 7),
            ("owned.tif", 8),
            ("owned.tga", 9),
            ("owned.icns", 10),
            ("owned.svg", 11),
        ] {
            assert_eq!(profile(name), Some((kind, IMAGE_BYTES)));
        }
        for extension in ["avif", "raw", "psd", "exr", "pdf", "svgz"] {
            assert!(profile(&format!("owned.{extension}")).is_none());
        }
        assert_eq!(profile("owned.heif").is_some(), cfg!(target_os = "macos"));
        assert!(image_dimensions(4, b"GIF89a").is_ok());
        assert!(image_dimensions(4, b"RIFF1234WEBP").is_err());
        assert!(image_dimensions(7, b"RIFF1234WEBP").is_ok());
        assert!(image_dimensions(7, b"GIF89a").is_err());
        let mut heif = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec();
        assert_eq!(
            image_dimensions(12, &heif).is_ok(),
            cfg!(target_os = "macos")
        );
        heif[20..24].copy_from_slice(b"avif");
        assert!(image_dimensions(12, &heif).is_err());
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&4032u32.to_be_bytes());
        png.extend_from_slice(&3024u32.to_be_bytes());
        png.extend([0; 9]);
        assert!(image_dimensions(2, &png).is_ok());
    }
    #[test]
    fn text_is_strict_plain_data_and_limits_include_skipped_work() {
        assert_eq!(
            text("sample.txt", b"<script>example</script>").unwrap(),
            b"<script>example</script>"
        );
        assert_eq!(
            text("sample.txt", &[0xff, 0xfe, 0x2d, 0x4e]).unwrap(),
            "中".as_bytes()
        );
        assert!(text("sample.txt", &[0xff]).is_err());
        assert!(text("sample.txt", b"binary\0").is_err());
        assert_eq!(
            text("sample.txt", b"%PDF-1.7\n"),
            Err("preview_unsupported")
        );
        assert!(profile("archive.html").is_none());
        assert_eq!(profile("image.svg"), Some((11, IMAGE_BYTES)));
        let mut sink = Sink {
            bytes: zeroize::Zeroizing::new(Vec::new()),
            limit: 3,
            work: 0,
            work_limit: WORK_BYTES,
            precharged: 0,
            auxiliary: 0,
            failure: None,
        };
        assert_eq!(sink.write_chunk(b"four"), Err(DecodeError::Limit));
        assert!(sink.bytes.is_empty());
        assert_eq!(sink.charge_skipped(WORK_BYTES + 1), Err(DecodeError::Limit));
    }
    #[test]
    fn preview_charges_prepaid_output_once_and_keeps_its_own_ceiling() {
        let mut sink = Sink {
            bytes: zeroize::Zeroizing::new(Vec::new()),
            limit: 5,
            work: 0,
            work_limit: WORK_BYTES,
            precharged: 0,
            auxiliary: 0,
            failure: None,
        };
        assert_eq!(
            sink.write_precharged_chunk(b"x"),
            Err(DecodeError::Integrity)
        );
        sink.charge_skipped(WORK_BYTES - 1).unwrap();
        sink.write_precharged_chunk(b"abc").unwrap();
        assert_eq!(sink.work, WORK_BYTES - 1);
        sink.write_chunk(b"d").unwrap();
        assert_eq!(sink.write_chunk(b"x"), Err(DecodeError::Limit));
        assert_eq!(sink.failure, Some("preview_work_limit"));
        assert_eq!(sink.write_precharged_chunk(b"ef"), Err(DecodeError::Limit));
        assert_eq!(sink.failure, Some("preview_limit"));
        assert_eq!(sink.bytes.as_slice(), b"abcd");
    }

    #[test]
    fn compressed_tar_preparation_and_selected_read_share_the_preview_budget() {
        use std::io::Write;
        fn header(name: &[u8], size: usize) -> [u8; 512] {
            let mut block = [0; 512];
            block[..name.len()].copy_from_slice(name);
            block[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
            block[148..156].fill(b' ');
            block[156] = b'0';
            block[257..265].copy_from_slice(b"ustar\x0000");
            let checksum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
            block[148..154].copy_from_slice(format!("{checksum:06o}").as_bytes());
            block[154] = 0;
            block
        }

        let root = std::env::temp_dir().join(format!(
            "xdzip-preview-tar-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("owned.tar.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            std::fs::File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        let block = [0; 64 * 1024];
        let prefix_blocks = 33 * 16;
        encoder
            .write_all(&header(b"first.bin", prefix_blocks * block.len()))
            .unwrap();
        for _ in 0..prefix_blocks {
            encoder.write_all(&block).unwrap();
        }
        encoder.write_all(&header(b"last.txt", 4)).unwrap();
        let mut data = [0; 1536];
        data[..4].copy_from_slice(b"text");
        encoder.write_all(&data).unwrap();
        encoder.finish().unwrap();

        let control = Cancellation::default();
        let archive = Archive::open(&path, &control).unwrap();
        assert_eq!(
            archive.preview(2, None, &control).unwrap_err(),
            "preview_continue"
        );
        assert_eq!(
            archive
                .preview_with_mode(2, None, &control, Mode::Extended)
                .unwrap()
                .bytes,
            b"text"
        );
        control.cancel();
        assert_eq!(
            archive
                .preview_with_mode(2, None, &control, Mode::Extended)
                .unwrap_err(),
            "cancelled"
        );
        drop(archive);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn inspector_assets_reject_oversize_entries_before_decoding() {
        let control = Cancellation::default();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/zip/normal.zip");
        let archive = Archive::open(&path, &control).unwrap();
        let mut entry = archive.entry(2).unwrap();
        for (name, kind, limit) in [
            ("sample.TTF", 13, 16 << 20),
            ("sample.otf", 13, 16 << 20),
            ("film.MOV", 14, 64 << 20),
            ("audio.flac", 14, 64 << 20),
        ] {
            assert_eq!(profile(name), Some((kind, limit)));
            assert_eq!(viewer_image_kind(name), 0);
            assert!(!supports_name(name));
            entry.size = limit as u64 + 1;
            assert_eq!(
                archive
                    .read_verified(&entry, None, &control, Mode::Extended, limit, None)
                    .unwrap_err(),
                "preview_limit"
            );
        }
    }
    #[test]
    fn actual_preview_checks_physical_identity_password_integrity_and_cancellation() {
        let control = Cancellation::default();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/zip/normal.zip");
        let archive = Archive::open(&path, &control).unwrap();
        let content = archive.preview(2, None, &control).unwrap();
        assert_eq!(content.entry, 2);
        assert_eq!(content.kind, 1);
        assert!(!content.bytes.is_empty());
        assert!(archive.preview(1, None, &control).is_err());
        control.cancel();
        assert_eq!(archive.preview(2, None, &control).unwrap_err(), "cancelled");
    }
    #[test]
    fn encrypted_preview_authenticates_before_releasing_any_plaintext() {
        let root = std::env::temp_dir().join(format!(
            "xdzip-preview-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("owned.zip");
        let script = "# 更新状态\r\nWrite-Output '执行完成'\r\n";
        let encoded_script = script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        let xml = "<?xml version='1.0' encoding='GB2312'?><update>更新完成</update>";
        let (encoded_xml, _, failed) = encoding_rs::GB18030.encode(xml);
        assert!(!failed);
        let mut bytes = crate::extraction::password_tests::archive_bytes(
            &[
                ("README", b"Plain text", None, false),
                ("notes.custom", b"Plain text", None, false),
                ("invalid.custom", b"binary\0", None, false),
                ("updated.ps1", &encoded_script, None, false),
                ("PolicyManagement.xml", &encoded_xml, None, false),
                (
                    "route.gpx",
                    b"<?xml version=\"1.0\"?><gpx/>",
                    Some("owned-preview-password"),
                    false,
                ),
            ],
            0,
        );
        std::fs::write(&path, &bytes).unwrap();
        let control = Cancellation::default();
        let archive = Archive::open(&path, &control).unwrap();
        assert_eq!(
            archive.preview(6, None, &control).unwrap_err(),
            "preview_unsupported"
        );
        let powershell = archive.preview(4, None, &control).unwrap();
        assert_eq!(powershell.kind, 1);
        assert_eq!(powershell.bytes, script.as_bytes());
        assert_eq!(
            archive.preview(5, None, &control).unwrap().bytes,
            xml.as_bytes()
        );
        for id in [1, 2] {
            let content = archive
                .preview_with_text_fallback(id, None, &control, Mode::Automatic, true)
                .unwrap();
            assert_eq!(content.kind, 1);
            assert_eq!(content.bytes, b"Plain text");
        }
        assert_eq!(
            archive
                .preview_with_text_fallback(3, None, &control, Mode::Automatic, true)
                .unwrap_err(),
            "preview_encoding"
        );
        let preview = |archive: &Archive, password| {
            archive.preview_with_text_fallback(6, password, &control, Mode::Automatic, true)
        };
        assert_eq!(preview(&archive, None).unwrap_err(), "password_required");
        let wrong = Password::new("different".into()).unwrap();
        assert_eq!(
            preview(&archive, Some(&wrong)).unwrap_err(),
            "wrong_password"
        );
        let correct = Password::new("owned-preview-password".into()).unwrap();
        assert_eq!(
            preview(&archive, Some(&correct)).unwrap().bytes,
            b"<?xml version=\"1.0\"?><gpx/>"
        );
        drop(archive);
        let central = bytes.windows(4).position(|b| b == b"PK\x01\x02").unwrap();
        bytes[central - 1] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        let archive = Archive::open(&path, &control).unwrap();
        assert!(preview(&archive, Some(&correct)).is_err());
        drop(archive);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn images_reject_oversize_headers_and_non_raster_formats() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&16384u32.to_be_bytes());
        png.extend_from_slice(&16384u32.to_be_bytes());
        png.extend([0; 9]);
        assert_eq!(image_dimensions(2, &png), Err("preview_image_limit"));
        assert_eq!(image_dimensions(2, b"<svg>"), Err("preview_unsupported"));
        assert_eq!(
            image_dimensions(3, &[0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff]),
            Err("preview_unsupported")
        );
    }
}
