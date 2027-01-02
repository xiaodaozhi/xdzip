//! Shared borrowed worker I/O. Format logic remains in independent codec crates.
mod cab;
mod rar;
mod seven;
use std::io::{self, Read, Seek, SeekFrom};
use xdzip_codec_api::payload::{DecodeError, DecodedSink, PayloadCodec};
use xdzip_codec_api::{
    Cancellation, Entry, Format, MetadataCodec, ReadSource, ScanError, ScanLimits,
};
use xdzip_codec_optical::OpticalCodec;

fn emit_metadata(index: u64, flags: u8, row: &Entry, name: &[u8]) -> u8 {
    let crc = row
        .details
        .crc
        .map(|(value, bits)| format!("{bits}:{value}"));
    ffi::emit_row(
        index,
        flags,
        row.size,
        row.packed_size,
        row.modified_dos,
        row.method,
        name,
        row.details.encryption.as_deref().unwrap_or_default(),
        crc.as_deref().unwrap_or_default(),
        row.details.attributes.as_deref().unwrap_or_default(),
        &row.details.comment,
    )
}

// CXX validates layouts and borrows all slices synchronously. The C++ callbacks
// catch every exception and return stable errors. They retain no Rust pointers,
// and only use the worker's already authorized pipe protocol, never pathnames.
#[allow(unsafe_code)]
#[cxx::bridge(namespace = "xdzip::codec_bridge")]
mod ffi {
    struct LocalCalendar {
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        valid: bool,
    }
    struct CreationRow {
        name: String,
        size: u64,
        old_index: u64,
        modified_unix: i64,
        directory: bool,
    }
    struct CreationOptions {
        level: u8,
        copy: bool,
        solid: bool,
        encrypt_headers: bool,
    }
    struct Transfer {
        value: u64,
        error: u8,
    }
    unsafe extern "C++" {
        include!("host.hpp");
        fn project_local_calendar(kind: u8, value: u64) -> LocalCalendar;
        fn oem_to_ansi_wide(input: &[u16], output: &mut [u16]) -> Transfer;
        fn wide_to_ansi(input: &[u16], output: &mut [u8]) -> Transfer;
        fn wide_to_local_prefix(input: &[u32], output: &mut [u8]) -> Transfer;
        fn read_bytes(offset: u64, buffer: &mut [u8]) -> Transfer;
        fn read_input_bytes(index: u32, buffer: &mut [u8]) -> Transfer;
        fn write_archive_at(offset: u64, bytes: &[u8]) -> u8;
        fn emit_creation_progress(bytes: u64, name: &[u8]) -> u8;
        #[allow(clippy::too_many_arguments)]
        fn emit_row(
            index: u64,
            flags: u8,
            size: u64,
            packed: u64,
            dos: u32,
            method: u16,
            name: &[u8],
            encryption: &str,
            crc: &str,
            attributes: &str,
            comment: &[u8],
        ) -> u8;
        fn emit_data(bytes: &[u8]) -> u8;
        fn emit_archive_comment(present: bool, text: &str) -> u8;
        fn emit_precharged_data(bytes: &[u8]) -> u8;
        fn emit_work(bytes: u64) -> u8;
        fn emit_auxiliary(bytes: u64) -> u8;
        fn complete_entry(index: u64) -> Transfer;
    }
    extern "Rust" {
        #[allow(clippy::too_many_arguments)]
        fn run_rar(
            operation: u8,
            length: u64,
            selected: u64,
            entries: u32,
            name_bytes: u32,
            volumes: &[u64],
            comment_ids: &[u64],
            password: &str,
            has_password: bool,
        ) -> u8;
        #[allow(clippy::too_many_arguments)]
        fn run_seven(
            operation: u8,
            length: u64,
            selected: u64,
            entries: u32,
            name_bytes: u32,
            volumes: &[u64],
            password: &str,
            has_password: bool,
            records: &[CreationRow],
            options: &CreationOptions,
        ) -> u8;
        #[allow(clippy::too_many_arguments)]
        fn run_optical(
            operation: u8,
            format: u8,
            length: u64,
            selected: u64,
            entries: u32,
            name_bytes: u32,
            volumes: &[u64],
            wim_images: &[u32],
            password: &str,
            has_password: bool,
        ) -> u8;
        fn run_cab(
            operation: u8,
            length: u64,
            selected: u64,
            entries: u32,
            name_bytes: u32,
            volumes: &[u64],
            volume_names: &[u8],
        ) -> u8;
    }
}

// Arguments are borrowed only for this synchronous call. No unwind crosses
// CXX. An abort terminates this worker and the host rejects incomplete output;
// there is no alternate decoder or failure fallback.
#[allow(clippy::too_many_arguments)]
fn run_rar(
    operation: u8,
    length: u64,
    selected: u64,
    entries: u32,
    name_bytes: u32,
    volumes: &[u64],
    comment_ids: &[u64],
    password: &str,
    has_password: bool,
) -> u8 {
    match std::panic::catch_unwind(|| {
        rar::run(
            operation,
            length,
            selected,
            entries,
            name_bytes,
            volumes,
            comment_ids,
            password,
            has_password,
        )
    }) {
        Ok(Ok(())) => 0,
        Ok(Err(code)) => code,
        Err(_) => 2,
    }
}

struct Source {
    length: u64,
    position: u64,
    volumes: Vec<u64>,
    volume_names: Vec<Vec<u8>>,
    wim_images: Option<Vec<u32>>,
}
impl Read for Source {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.length || output.is_empty() {
            return Ok(0);
        }
        let count = (self.length - self.position).min(output.len().min(64 * 1024) as u64) as usize;
        let result = ffi::read_bytes(self.position, &mut output[..count]);
        if result.error != 0 {
            return Err(io::Error::other(wire_scan(result.error)));
        }
        let read =
            usize::try_from(result.value).map_err(|_| io::Error::other(ScanError::Invalid))?;
        if read > count {
            return Err(io::Error::other(ScanError::Invalid));
        }
        self.position += read as u64;
        Ok(read)
    }
}
impl Seek for Source {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let at = match position {
            SeekFrom::Start(at) => i128::from(at),
            SeekFrom::Current(delta) => i128::from(self.position) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.length) + i128::from(delta),
        };
        let at = u64::try_from(at).map_err(|_| io::Error::other(ScanError::Invalid))?;
        if at > self.length {
            return Err(io::Error::other(ScanError::Invalid));
        }
        self.position = at;
        Ok(at)
    }
}
impl ReadSource for Source {
    fn wim_images(&self) -> Option<&[u32]> {
        self.wim_images.as_deref()
    }
    fn oem_to_ansi_wide(
        &self,
        input: &[u16],
        output: &mut [u16],
    ) -> Result<Option<usize>, ScanError> {
        let result = ffi::oem_to_ansi_wide(input, output);
        projection_count(result, output.len())
    }
    fn wide_to_ansi(&self, input: &[u16], output: &mut [u8]) -> Result<Option<usize>, ScanError> {
        let result = ffi::wide_to_ansi(input, output);
        projection_count(result, output.len())
    }
    fn wide_to_local_prefix(
        &self,
        input: &[u32],
        output: &mut [u8],
    ) -> Result<Option<usize>, ScanError> {
        let result = ffi::wide_to_local_prefix(input, output);
        projection_count(result, output.len())
    }
    fn local_calendar(
        &self,
        timestamp: xdzip_codec_api::time::Timestamp,
    ) -> Result<Option<xdzip_codec_api::time::Calendar>, ScanError> {
        use xdzip_codec_api::time::{Calendar, Timestamp};
        let (kind, value) = match timestamp {
            Timestamp::Filetime(value) => (0, value),
            Timestamp::UnixSeconds(value) => (1, value),
        };
        let value = ffi::project_local_calendar(kind, value);
        if !value.valid {
            return Ok(None);
        }
        let calendar = Calendar {
            year: value.year,
            month: value.month,
            day: value.day,
            hour: value.hour,
            minute: value.minute,
            second: value.second,
        };
        // CXX borrows no data here. Validate the returned scalar fields rather
        // than trusting an invalid OS result as a packed display timestamp.
        Ok(calendar.is_valid().then_some(calendar))
    }
    fn volume_lengths(&self) -> Option<&[u64]> {
        (!self.volumes.is_empty()).then_some(self.volumes.as_slice())
    }
    fn volume_names(&self) -> Option<&[Vec<u8>]> {
        (!self.volume_names.is_empty()).then_some(self.volume_names.as_slice())
    }
}
fn projection_count(result: ffi::Transfer, capacity: usize) -> Result<Option<usize>, ScanError> {
    if result.error != 0 {
        return Err(wire_scan(result.error));
    }
    let count = usize::try_from(result.value).map_err(|_| ScanError::Limit)?;
    if count >= capacity {
        return Err(ScanError::Invalid);
    }
    Ok(Some(count))
}
fn wire_scan(code: u8) -> ScanError {
    match code {
        1 => ScanError::Io,
        3 => ScanError::Unsupported,
        4 => ScanError::Limit,
        5 => ScanError::Cancelled,
        9 => ScanError::MissingVolume,
        10 => ScanError::PasswordOrIntegrity,
        _ => ScanError::Invalid,
    }
}
fn scan_wire(error: ScanError) -> u8 {
    match error {
        ScanError::Io | ScanError::SourceChanged => 1,
        ScanError::Unsupported => 3,
        ScanError::Limit => 4,
        ScanError::Cancelled => 5,
        ScanError::MissingVolume => 9,
        ScanError::PasswordRequired => 6,
        ScanError::WrongPassword => 7,
        ScanError::PasswordOrIntegrity => 10,
        _ => 2,
    }
}
fn decode_wire(error: DecodeError) -> u8 {
    match error {
        DecodeError::SourceIo => 1,
        DecodeError::Unsupported => 3,
        DecodeError::Limit => 4,
        DecodeError::Cancelled => 5,
        DecodeError::Output => 8,
        DecodeError::PasswordRequired => 6,
        DecodeError::WrongPassword => 7,
        DecodeError::PasswordOrIntegrity => 10,
        _ => 2,
    }
}
struct Output;
impl DecodedSink for Output {
    fn charge_auxiliary(&mut self, mut bytes: u64) -> Result<(), DecodeError> {
        while bytes != 0 {
            let take = bytes.min(64 * 1024);
            match ffi::emit_auxiliary(take) {
                0 => (),
                4 => return Err(DecodeError::Limit),
                5 => return Err(DecodeError::Cancelled),
                _ => return Err(DecodeError::Output),
            }
            bytes -= take;
        }
        Ok(())
    }
    fn write_precharged_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        for chunk in bytes.chunks(64 * 1024) {
            match ffi::emit_precharged_data(chunk) {
                0 => (),
                4 => return Err(DecodeError::Limit),
                5 => return Err(DecodeError::Cancelled),
                _ => return Err(DecodeError::Output),
            }
        }
        Ok(())
    }
    fn charge_skipped(&mut self, mut bytes: u64) -> Result<(), DecodeError> {
        while bytes != 0 {
            let take = bytes.min(64 * 1024);
            match ffi::emit_work(take) {
                0 => (),
                4 => return Err(DecodeError::Limit),
                5 => return Err(DecodeError::Cancelled),
                _ => return Err(DecodeError::Output),
            }
            bytes -= take;
        }
        Ok(())
    }
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        for chunk in bytes.chunks(64 * 1024) {
            match ffi::emit_data(chunk) {
                0 => (),
                4 => return Err(DecodeError::Limit),
                5 => return Err(DecodeError::Cancelled),
                _ => return Err(DecodeError::Output),
            }
        }
        Ok(())
    }
}
#[allow(clippy::too_many_arguments)]
fn run(
    operation: u8,
    format: u8,
    length: u64,
    selected: u64,
    entries: u32,
    name_bytes: u32,
    volumes: &[u64],
    wim_images: &[u32],
    password: Option<&str>,
) -> Result<(), u8> {
    if !matches!(operation, 0 | 1 | 3) {
        return Err(3);
    }
    let format = match format {
        9 => Format::Iso,
        10 => Format::Udf,
        13 => Format::Vhdx,
        14 => Format::Gho,
        12 => Format::Vhd,
        11 => Format::Wim,
        _ => return Err(3),
    };
    let codec = OpticalCodec { format };
    let control = Cancellation::default();
    let mut source = Source {
        length,
        position: 0,
        volumes: volumes.to_vec(),
        volume_names: Vec::new(),
        wim_images: wim_images.strip_prefix(&[0]).map(<[u32]>::to_vec),
    };
    let limits = ScanLimits {
        entries: entries as usize,
        name_bytes: name_bytes as usize,
        ..ScanLimits::for_catalog(format)
    };
    if operation != 0
        && matches!(
            format,
            Format::Wim | Format::Vhd | Format::Vhdx | Format::Gho
        )
    {
        let mut reader = codec
            .indexed_payload_with_password(&mut source, &control, limits, password)
            .map_err(decode_wire)?;
        let mut id = selected;
        loop {
            if operation == 3 {
                let (row, count) = reader
                    .indexed_entry(usize::try_from(id).map_err(|_| 2)?)
                    .ok_or(2)?;
                let flags = u8::from(row.directory)
                    | (u8::from(row.encrypted) << 1)
                    | (u8::from(row.link) << 2)
                    | (u8::from(row.warning) << 3);
                // The page length and local ordinal travel together. No data
                // may leave the worker before the host acknowledges identity.
                let code = emit_metadata(((count as u64) << 32) | id, flags, row, &row.raw_name);
                if code != 0 {
                    return Err(code);
                }
            }
            reader
                .decode_index(usize::try_from(id).map_err(|_| 2)?, &mut Output, &control)
                .map_err(decode_wire)?;
            if operation != 3 {
                return Ok(());
            }
            let next = ffi::complete_entry(id);
            if next.error != 0 {
                return Err(next.error);
            }
            if next.value >= limits.entries as u64 {
                return Err(2);
            }
            id = next.value;
        }
    }
    if operation == 0 && selected == u64::MAX - 1 {
        let mut index = 0;
        let mut failed = None;
        let emit = |row: Entry| {
            let flags = u8::from(row.directory)
                | (u8::from(row.encrypted) << 1)
                | (u8::from(row.link) << 2)
                | (u8::from(row.warning) << 3);
            let code = emit_metadata(index, flags, &row, &row.raw_name);
            if code != 0 {
                failed = Some(code);
                return Err(ScanError::Io);
            }
            index += 1;
            Ok(())
        };
        let result = if format == Format::Wim {
            codec.stream_wim(&mut source, &control, limits, emit)
        } else {
            codec.stream_disk(&mut source, &control, limits, password, emit)
        };
        return result.map_err(|e| failed.unwrap_or_else(|| scan_wire(e)));
    }
    let rows =
        if operation == 0 && selected == u64::MAX && matches!(format, Format::Vhd | Format::Vhdx) {
            vec![
                codec
                    .disk_identity(&mut source, &control, limits)
                    .map_err(scan_wire)?,
            ]
        } else {
            codec
                .scan_with_password(&mut source, &control, limits, password)
                .map_err(scan_wire)?
        };
    if operation == 0 {
        for (index, row) in rows.iter().enumerate() {
            // Preserve the parser's namespace declaration through the wire.
            // Successfully decoded legacy bytes can themselves be valid UTF-8,
            // and must still participate in the host's whole-archive decision.
            let raw = format == Format::Iso
                && matches!(
                    row.name_encoding,
                    xdzip_codec_api::names::NameEncoding::UnmarkedUtf8
                        | xdzip_codec_api::names::NameEncoding::Legacy(_)
                        | xdzip_codec_api::names::NameEncoding::Unresolved
                );
            let flags = u8::from(row.directory)
                | (u8::from(row.link) << 2)
                | (u8::from(row.warning) << 3)
                | (u8::from(row.encrypted) << 1)
                | if raw { 0x10 } else { 0 };
            let error = emit_metadata(index as u64, flags, row, &row.raw_name);
            if error != 0 {
                return Err(error);
            }
        }
        return Ok(());
    }
    decode_rows(operation, selected, &codec, &mut source, &rows, &control)
}
fn decode_rows(
    operation: u8,
    selected: u64,
    codec: &dyn PayloadCodec,
    source: &mut Source,
    rows: &[Entry],
    control: &Cancellation,
) -> Result<(), u8> {
    decode_rows_with_password(operation, selected, codec, source, rows, control, None)
}
fn decode_rows_with_password(
    operation: u8,
    selected: u64,
    codec: &dyn PayloadCodec,
    source: &mut Source,
    rows: &[Entry],
    control: &Cancellation,
    password: Option<&str>,
) -> Result<(), u8> {
    let mut reader = codec
        .open_payload_with_password(source, rows, control, password)
        .map_err(decode_wire)?;
    let mut selected = selected;
    loop {
        let index = usize::try_from(selected).map_err(|_| 2)?;
        let row = rows.get(index).ok_or(2)?;
        reader
            .decode_with_password(row, &mut Output, control, password)
            .map_err(decode_wire)?;
        if operation != 3 {
            return Ok(());
        }
        let next = ffi::complete_entry(selected);
        if next.error != 0 {
            return Err(next.error);
        }
        if next.value <= selected || next.value >= rows.len() as u64 {
            return Err(2);
        }
        selected = next.value;
    }
}
#[allow(clippy::too_many_arguments)]
fn run_optical(
    operation: u8,
    format: u8,
    length: u64,
    selected: u64,
    entries: u32,
    name_bytes: u32,
    volumes: &[u64],
    wim_images: &[u32],
    password: &str,
    has_password: bool,
) -> u8 {
    // No unwind crosses the generated CXX boundary. OOM/abort still kills only
    // this isolated worker; the host rejects its incomplete staged output.
    match std::panic::catch_unwind(|| {
        run(
            operation,
            format,
            length,
            selected,
            entries,
            name_bytes,
            volumes,
            wim_images,
            has_password.then_some(password),
        )
    }) {
        Ok(Ok(())) => 0,
        Ok(Err(code)) => code,
        Err(_) => 2,
    }
}
// Scalar controls mirror the existing bounded worker request on this boundary.
#[allow(clippy::too_many_arguments)]
fn run_cab(
    operation: u8,
    length: u64,
    selected: u64,
    entries: u32,
    name_bytes: u32,
    volumes: &[u64],
    volume_names: &[u8],
) -> u8 {
    // The slice arguments are borrowed only during this synchronous call.
    // As for optical images, a panic cannot cross the CXX boundary.
    match std::panic::catch_unwind(|| {
        cab::run(
            operation,
            length,
            selected,
            entries,
            name_bytes,
            volumes,
            volume_names,
        )
    }) {
        Ok(Ok(())) => 0,
        Ok(Err(code)) => code,
        Err(_) => 2,
    }
}
#[allow(clippy::too_many_arguments)]
fn run_seven(
    operation: u8,
    length: u64,
    selected: u64,
    entries: u32,
    name_bytes: u32,
    volumes: &[u64],
    password: &str,
    has_password: bool,
    records: &[ffi::CreationRow],
    options: &ffi::CreationOptions,
) -> u8 {
    // Every CXX slice/string remains borrowed only for this synchronous call.
    // Panics become worker failure, and the host discards incomplete staging.
    match std::panic::catch_unwind(|| {
        seven::run(
            operation,
            length,
            selected,
            entries,
            name_bytes,
            volumes,
            has_password.then_some(password),
            records,
            options,
        )
    }) {
        Ok(Ok(())) => 0,
        Ok(Err(code)) => code,
        Err(_) => 2,
    }
}
