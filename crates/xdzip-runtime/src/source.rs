//! Best-effort source version checks, never an atomic filesystem snapshot claim.
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use xdzip_codec_api::ScanError;
use xdzip_io::VolumeDirectory;

mod alz;
mod egg;
mod pea;

#[derive(Clone, Eq, PartialEq)]
pub(crate) struct SourceVersion {
    protected_identity: xdzip_io::FileIdentity,
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64),
    #[cfg(windows)]
    identity: (u64, u64),
}
impl SourceVersion {
    pub(crate) fn same_identity(&self, other: &Self) -> bool {
        self.protected_identity == other.protected_identity
    }
    pub fn read(file: &File) -> Result<Self, ScanError> {
        let metadata = file.metadata().map_err(|_| ScanError::Io)?;
        if !metadata.is_file() {
            return Err(ScanError::SourceChanged);
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(windows)]
        let info = winapi_util::file::information(file).map_err(|_| ScanError::Io)?;
        Ok(Self {
            protected_identity: xdzip_io::FileIdentity::read(file).map_err(|_| ScanError::Io)?,
            length: metadata.len(),
            modified: metadata.modified().map_err(|_| ScanError::Io)?,
            created: metadata.created().ok(),
            #[cfg(unix)]
            identity: (metadata.dev(), metadata.ino()),
            // Creation time can survive a same-name replacement on NTFS. Compare
            // the opened file's volume/index through the dependency's safe wrapper.
            #[cfg(windows)]
            identity: (info.volume_serial_number(), info.file_index()),
        })
    }
}
pub(crate) struct Source {
    parts: Vec<Part>,
    ancestors: Vec<Part>,
    pub(crate) parent_entry: u64,
    lengths: Vec<u64>,
    cab_names: Option<Vec<Vec<u8>>>,
    cached: Option<(usize, File)>,
    volume_directory: Option<Arc<VolumeDirectory>>,
    split: bool,
    name: PathBuf,
    position: u64,
    tail: Option<std::sync::Arc<xdzip_codec_zip::split::NormalizedTail>>,
    pub(crate) wim_images: Option<Vec<u32>>,
    pub(crate) wim_pages: Vec<xdzip_codec_api::WimPage>,
    filename_encoding: Option<&'static str>,
}
#[derive(Clone)]
struct Part {
    external: Option<Arc<VolumeDirectory>>,
    path: PathBuf,
    version: SourceVersion,
    start: u64,
    offset: u64,
    length: u64,
}
impl Part {
    fn whole(path: PathBuf, version: SourceVersion, start: u64) -> Self {
        Self {
            path,
            external: None,
            length: version.length,
            version,
            start,
            offset: 0,
        }
    }
}

pub(crate) fn open_companion(directory: &VolumeDirectory, path: &Path) -> Result<File, ScanError> {
    directory
        .open_part(path.file_name().ok_or(ScanError::Invalid)?)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                ScanError::MissingVolume
            } else {
                ScanError::Io
            }
        })
}

pub(crate) fn ghost_number(stem: &str, name: &str) -> Option<usize> {
    let digits = name.strip_suffix(".ghs")?.strip_prefix(stem)?;
    if stem.is_empty()
        || (digits.len() != 3 && digits.len() != 8usize.saturating_sub(stem.len()))
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

// Only an explicit list starting with this very primary may authorize
// out-of-directory volumes. Never follow paths stored in the image.
fn image_override(path: &Path, ext: &str) -> Result<Option<Vec<PathBuf>>, ScanError> {
    let Some(spec) = std::env::var_os("XDZIP_IMAGE_PARTS") else {
        return Ok(None);
    };
    let paths: Vec<_> = std::env::split_paths(&spec).take(1025).collect();
    if paths.first().map(PathBuf::as_path) != Some(path) {
        return Ok(None);
    }
    if paths.len() < 2
        || paths.len() > 1024
        || paths.iter().enumerate().any(|(i, p)| {
            let suffix = if i > 0 && ext == "gho" { "ghs" } else { ext };
            !p.is_absolute()
                || !p
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case(suffix))
        })
    {
        return Err(ScanError::Invalid);
    }
    Ok(Some(paths))
}

fn image_parts(
    dir: &VolumeDirectory,
    paths: Vec<PathBuf>,
    selected: &str,
    version: &SourceVersion,
    control: &xdzip_codec_api::Cancellation,
) -> Result<Vec<Part>, ScanError> {
    if paths.iter().all(|p| p.parent() == Some(dir.path())) {
        return admit_parts(dir, paths, selected, version, control);
    }
    let mut parts = Vec::new();
    let mut start = 0u64;
    for (i, path) in paths.into_iter().enumerate() {
        control.check()?;
        let held = if i == 0 {
            None
        } else {
            Some(Arc::new(
                VolumeDirectory::open(&path).map_err(|_| ScanError::MissingVolume)?,
            ))
        };
        let stamp = SourceVersion::read(&open_companion(held.as_deref().unwrap_or(dir), &path)?)?;
        if i == 0 && &stamp != version {
            return Err(ScanError::SourceChanged);
        }
        if stamp.length == 0 || parts.iter().any(|p: &Part| p.version.same_identity(&stamp)) {
            return Err(ScanError::Invalid);
        }
        let mut part = Part::whole(path, stamp, start);
        part.external = held;
        start = start.checked_add(part.length).ok_or(ScanError::Limit)?;
        parts.push(part);
    }
    Ok(parts)
}

fn admit_parts(
    directory: &VolumeDirectory,
    paths: Vec<PathBuf>,
    selected: &str,
    selected_version: &SourceVersion,
    control: &xdzip_codec_api::Cancellation,
) -> Result<Vec<Part>, ScanError> {
    let mut parts = Vec::new();
    let mut start = 0u64;
    let mut selected_seen = false;
    for path in paths {
        control.check()?;
        let file = open_companion(directory, &path)?;
        let version = SourceVersion::read(&file)?;
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(selected))
        {
            if &version != selected_version {
                return Err(ScanError::SourceChanged);
            }
            selected_seen = true;
        }
        if version.length == 0 {
            return Err(ScanError::Invalid);
        }
        let next = start.checked_add(version.length).ok_or(ScanError::Limit)?;
        parts.push(Part::whole(path, version, start));
        start = next;
    }
    if !selected_seen {
        return Err(ScanError::SourceChanged);
    }
    Ok(parts)
}

/// Reader and writer reserve every numeric sibling that participates in numbered-volume discovery,
/// including malformed or out-of-range numbers that would cause the reader to reject the group.
pub(crate) fn numbered_volume_name(name: &str) -> Option<(&str, &str)> {
    let (base, extension) = name.rsplit_once('.')?;
    let (_, format) = base.rsplit_once('.')?;
    (extension.len() >= 3
        && extension.bytes().all(|c| c.is_ascii_digit())
        && (format.eq_ignore_ascii_case("zip") || format.eq_ignore_ascii_case("7z")))
    .then_some((base, extension))
}

impl Source {
    pub fn authenticate(
        &mut self,
        size: u64,
        digest: &str,
        control: &xdzip_codec_api::Cancellation,
    ) -> Result<(), ScanError> {
        use sha2::{Digest, Sha256};

        if self.length() != size {
            return Err(ScanError::SourceChanged);
        }
        let mut hash = Sha256::new();
        let mut chunk = [0; 64 * 1024];
        loop {
            control.check()?;
            let count = self.read(&mut chunk).map_err(|_| ScanError::Io)?;
            if count == 0 {
                break;
            }
            hash.update(&chunk[..count]);
        }
        if self.position != size || format!("{:x}", hash.finalize()) != digest {
            return Err(ScanError::SourceChanged);
        }
        self.validate()?;
        self.position = 0;
        Ok(())
    }

    fn reopen_part(&self, part: &Part) -> io::Result<File> {
        let path = &part.path;
        if let Some(external) = &part.external {
            external.validate()?;
            return external.open_part(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        }
        if let Some(directory) = &self.volume_directory {
            directory.open_part(path.file_name().ok_or(io::ErrorKind::InvalidInput)?)
        } else {
            xdzip_io::open_regular_readonly(path)
        }
    }

    pub fn new(file: File, path: PathBuf, version: SourceVersion) -> Self {
        Self {
            lengths: vec![version.length],
            cab_names: None,
            cached: Some((0, file)),
            volume_directory: None,
            split: false,
            name: path.clone(),
            parts: vec![Part::whole(path, version, 0)],
            position: 0,
            tail: None,
            wim_images: None,
            wim_pages: vec![],
            filename_encoding: None,
            ancestors: Vec::new(),
            parent_entry: 0,
        }
    }
    pub fn open(
        path: &std::path::Path,
        control: &xdzip_codec_api::Cancellation,
    ) -> Result<Self, ScanError> {
        Self::open_with_parent(path, control, None)
    }
    pub fn open_with_parent(
        path: &std::path::Path,
        control: &xdzip_codec_api::Cancellation,
        manual_parent: Option<&str>,
    ) -> Result<Self, ScanError> {
        // Hold the original parent before opening any member. Explicit standalone
        // selections can still open through a link or beneath a traverse-only parent.
        let mut directory = VolumeDirectory::open(path).ok();
        let mut file = match directory
            .as_ref()
            .zip(path.file_name())
            .and_then(|(directory, name)| directory.open_part(name).ok())
        {
            Some(file) => file,
            None => {
                directory = None;
                xdzip_io::open_regular_readonly(path).map_err(|_| ScanError::Io)?
            }
        };
        let version = SourceVersion::read(&file)?;
        let mut magic = [0; 4];
        let cabinet = file.read_exact(&mut magic).is_ok() && &magic == b"MSCF";
        file.seek(SeekFrom::Start(0)).map_err(|_| ScanError::Io)?;
        if cabinet && !crate::formats::recognized_tar(&mut file, control)? {
            let (cabinets, directory) =
                crate::source_cab::discover(path, &mut file, &version, directory, control)?;
            let mut parts = Vec::new();
            let mut names = Vec::new();
            let mut start = 0u64;
            for cabinet in cabinets {
                let next = start
                    .checked_add(cabinet.version.length)
                    .ok_or(ScanError::Limit)?;
                names.push(cabinet.name);
                parts.push(Part::whole(cabinet.path, cabinet.version, start));
                start = next;
            }
            let source = Self {
                lengths: parts.iter().map(|part| part.version.length).collect(),
                name: parts.first().ok_or(ScanError::Invalid)?.path.clone(),
                split: parts.len() > 1,
                parts,
                cab_names: Some(names),
                cached: directory.is_none().then_some((0, file)),
                volume_directory: directory.map(Arc::new),
                position: 0,
                tail: None,
                wim_images: None,
                wim_pages: vec![],
                filename_encoding: None,
                ancestors: Vec::new(),
                parent_entry: 0,
            };
            source.validate()?;
            return Ok(source);
        }
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(ScanError::Io)?;
        let lower = filename.to_ascii_lowercase();
        let complete_ghost = if magic[..3] == [254, 239, 1] && version.length >= 34 {
            file.seek(SeekFrom::End(-34)).map_err(|_| ScanError::Io)?;
            let mut end = [0u8; 10];
            file.read_exact(&mut end).map_err(|_| ScanError::Io)?;
            file.rewind().map_err(|_| ScanError::Io)?;
            end == [35, 0, 0, 0, 216, 24, 47, 1, 24, 0]
        } else {
            false
        };
        let continuation = magic[..3] == [254, 239, 9] && lower.ends_with(".ghs");
        if !complete_ghost
            && (continuation || (magic[..3] == [254, 239, 1] && lower.ends_with(".gho")))
        {
            let dir = directory.as_ref().ok_or(ScanError::MissingVolume)?;
            let manual = image_override(path, "gho")?;
            let paths = if let Some(paths) = manual {
                paths
            } else {
                let mut files = Vec::new();
                let mut primary = None;
                for (i, name) in dir.names().map_err(|_| ScanError::Io)?.enumerate() {
                    if i >= 100_000 {
                        return Err(ScanError::Limit);
                    }
                    control.check()?;
                    let item = name.map_err(|_| ScanError::Io)?;
                    let Some(name) = item.to_str() else { continue };
                    let key = name.to_ascii_lowercase();
                    if let Some(stem) = key.strip_suffix(".gho")
                        && (if continuation {
                            ghost_number(stem, &lower).is_some()
                        } else {
                            key == lower
                        })
                        && primary
                            .replace((stem.to_owned(), dir.path().join(&item)))
                            .is_some()
                    {
                        return Err(ScanError::Invalid);
                    }
                    if key.ends_with(".ghs") {
                        files.push((key, item));
                    }
                }
                let (stem, first) = primary.ok_or(ScanError::MissingVolume)?;
                let mut names = std::collections::BTreeMap::new();
                for (key, name) in files {
                    if let Some(n) = ghost_number(&stem, &key)
                        && (n == 0 || names.insert(n, dir.path().join(name)).is_some())
                    {
                        return Err(ScanError::Invalid);
                    }
                }
                if names.len() >= 1024 {
                    return Err(ScanError::Limit);
                }
                if !names.is_empty() && names.last_key_value().map(|(&n, _)| n) != Some(names.len())
                {
                    return Err(ScanError::MissingVolume);
                }
                let mut paths = vec![first];
                paths.extend(names.into_values());
                paths
            };
            if paths.len() > 1 {
                let mut parts = image_parts(dir, paths, filename, &version, control)?;
                let mut first = [0u8; 8];
                let mut head = open_companion(dir, &parts[0].path)?;
                if SourceVersion::read(&head)? != parts[0].version {
                    return Err(ScanError::SourceChanged);
                }
                head.read_exact(&mut first)
                    .map_err(|_| ScanError::Invalid)?;
                if first[..3] != [254, 239, 1] {
                    return Err(ScanError::Invalid);
                }
                let mut end = parts[0].length;
                for (index, part) in parts[1..].iter_mut().enumerate() {
                    let mut other =
                        open_companion(part.external.as_deref().unwrap_or(dir), &part.path)?;
                    if SourceVersion::read(&other)? != part.version {
                        return Err(ScanError::SourceChanged);
                    }
                    let mut header = [0u8; 512];
                    other
                        .read_exact(&mut header)
                        .map_err(|_| ScanError::Invalid)?;
                    let ordinal = index as u32 + 1;
                    let legacy = header[4..8] == first[4..] && header[8..].iter().all(|&b| b == 0);
                    let numbered = u32::from_le_bytes(first[4..8].try_into().unwrap())
                        .wrapping_add(ordinal)
                        .to_le_bytes()
                        == header[4..8]
                        && end.to_le_bytes() == header[8..16];
                    if header[..3] != [254, 239, 9]
                        || header[3] != first[3]
                        || !(legacy || numbered)
                        || part.length <= 512
                    {
                        return Err(ScanError::Invalid);
                    }
                    part.start = end;
                    part.offset = 512;
                    part.length -= 512;
                    end += part.length;
                }
                let name = parts[0].path.clone();
                let source = Self::split_source(parts, name, directory.ok_or(ScanError::Io)?);
                source.validate()?;
                return Ok(source);
            } else if continuation {
                return Err(ScanError::MissingVolume);
            }
        }
        // A locator embedded in an image never authorizes another pathname.
        // Automatic lookup is restricted to siblings. Explicit paths use
        // their own held directories and undergo the same identity checks.
        if let Some(dir) = directory.as_ref()
            && let Some((stem, suffix)) = filename.rsplit_once('.')
            && !stem.is_empty()
            && ((magic == *b"vhdx" && suffix.eq_ignore_ascii_case("vhdx"))
                || (magic == *b"cone" && suffix.eq_ignore_ascii_case("vhd")))
        {
            let mut paths = vec![dir.path().join(filename)];
            let codec = xdzip_codec_native::NativeCodec {
                format: if magic == *b"cone" {
                    xdzip_codec_api::Format::Vhd
                } else {
                    xdzip_codec_api::Format::Vhdx
                },
            };
            let (identity, mut parent) = codec.disk_identity(&mut file, control)?;
            file.rewind().map_err(|_| ScanError::Io)?;
            let mut visited = std::collections::BTreeSet::from([identity]);
            let mut hint = stem.to_owned();
            let mut versions = vec![version.clone()];
            let explicit = std::env::var_os("XDZIP_VHD_PARENTS")
                .map(|s| {
                    std::env::split_paths(&s)
                        .take(xdzip_codec_api::MAX_DISK_LAYERS)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let mut external = std::collections::BTreeMap::new();
            // An automatic scan may start a worker for every sibling. Remember
            // validated identities so an N-layer chain does not need N² probes.
            let mut catalog = None;
            while let Some(required) = parent {
                control.check()?;
                if paths.len() >= xdzip_codec_api::MAX_DISK_LAYERS {
                    return Err(ScanError::Limit);
                }
                if !visited.insert(required) {
                    return Err(ScanError::Invalid);
                }
                hint.push_str(".parent");
                // A user may disambiguate equal IDs with a same-directory leaf
                // name. This never grants an embedded locator authority.
                let manual = manual_parent
                    .filter(|_| paths.len() == 1)
                    .map(std::ffi::OsString::from)
                    .or_else(|| {
                        explicit
                            .get(paths.len() - 1)
                            .map(|p| p.as_os_str().to_owned())
                    })
                    .or_else(|| std::env::var_os("XDZIP_VHD_PARENT").filter(|_| paths.len() == 1));
                if let Some(path) = manual
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                {
                    if !path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(suffix))
                    {
                        return Err(ScanError::Invalid);
                    }
                    let held = Arc::new(
                        VolumeDirectory::open(&path).map_err(|_| ScanError::MissingVolume)?,
                    );
                    let mut file = open_companion(&held, &path)?;
                    let stamp = SourceVersion::read(&file)?;
                    let (id, next) = codec.disk_identity(&mut file, control)?;
                    if id != required {
                        return Err(ScanError::Invalid);
                    }
                    if SourceVersion::read(&file)? != stamp {
                        return Err(ScanError::SourceChanged);
                    }
                    external.insert(paths.len(), held);
                    paths.push(path);
                    versions.push(stamp);
                    parent = next;
                    continue;
                }
                let named = if let Some(name) = manual.as_ref() {
                    let leaf = std::path::Path::new(name);
                    if leaf.file_name() != Some(name.as_os_str())
                        || name.to_string_lossy().contains(['/', ':', '\\'])
                        || !leaf
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case(suffix))
                    {
                        return Err(ScanError::Invalid);
                    }
                    dir.path().join(name)
                } else {
                    dir.path().join(format!("{hint}.{suffix}"))
                };
                let probe = |path: &std::path::Path| -> Result<_, ScanError> {
                    let mut candidate = open_companion(dir, path)?;
                    let stamp = SourceVersion::read(&candidate)?;
                    let ids = codec.disk_identity(&mut candidate, control)?;
                    if SourceVersion::read(&candidate)? != stamp {
                        return Err(ScanError::SourceChanged);
                    }
                    Ok((ids, stamp))
                };
                let mut chosen = None;
                match if manual.is_none() && hint.len() + 1 + suffix.len() > 255 {
                    Err(ScanError::MissingVolume)
                } else {
                    probe(&named)
                } {
                    Ok(((id, next), stamp)) if id == required => {
                        chosen = Some((named, next, stamp))
                    }
                    Ok(_) => return Err(ScanError::Invalid),
                    Err(ScanError::MissingVolume) if manual.is_none() => {}
                    Err(e) => return Err(e),
                }
                if chosen.is_none() && catalog.is_none() {
                    let mut index = std::collections::BTreeMap::new();
                    let mut candidates = 0;
                    for (i, name) in dir.names().map_err(|_| ScanError::Io)?.enumerate() {
                        if i >= 100000 {
                            return Err(ScanError::Limit);
                        }
                        control.check()?;
                        let path = dir.path().join(name.map_err(|_| ScanError::Io)?);
                        if paths.contains(&path)
                            || !path
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case(suffix))
                        {
                            continue;
                        }
                        candidates += 1;
                        if candidates > xdzip_codec_api::MAX_DISK_LAYERS {
                            return Err(ScanError::Limit);
                        }
                        match probe(&path) {
                            Ok(((id, next), stamp)) if id != 0 => {
                                index
                                    .entry(id)
                                    .and_modify(|slot| *slot = None)
                                    .or_insert(Some((path, next, stamp)));
                            }
                            Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                            Err(ScanError::SourceChanged) => return Err(ScanError::SourceChanged),
                            _ => {}
                        }
                    }
                    catalog = Some(index);
                }
                if chosen.is_none()
                    && let Some(row) = catalog.as_mut().and_then(|c| c.remove(&required))
                {
                    chosen = Some(row.ok_or(ScanError::Invalid)?);
                }
                let (path, next, stamp) = chosen.ok_or(ScanError::MissingVolume)?;
                paths.push(path);
                versions.push(stamp);
                parent = next;
            }
            if paths.len() > 1 {
                let mut parts = Vec::with_capacity(paths.len());
                let mut start = 0u64;
                for (i, (path, stamp)) in paths.into_iter().zip(versions).enumerate() {
                    control.check()?;
                    let held = external.remove(&i);
                    let file = open_companion(held.as_deref().unwrap_or(dir), &path)?;
                    if SourceVersion::read(&file)? != stamp {
                        return Err(ScanError::SourceChanged);
                    }
                    let mut part = Part::whole(path, stamp, start);
                    start = start.checked_add(part.length).ok_or(ScanError::Limit)?;
                    part.external = held;
                    parts.push(part);
                }
                let name = parts[0].path.clone();
                let source = Self::split_source(parts, name, directory.ok_or(ScanError::Io)?);
                source.validate()?;
                return Ok(source);
            }
        }
        if magic == *b"MSWI" && lower.ends_with(".swm") {
            let mut header = [0u8; 44];
            file.read_exact(&mut header)
                .map_err(|_| ScanError::Invalid)?;
            file.rewind().map_err(|_| ScanError::Io)?;
            if &header[..8] == b"MSWIM\0\0\0" {
                let index = u16::from_le_bytes([header[40], header[41]]);
                let count = u16::from_le_bytes([header[42], header[43]]);
                if count > 1 {
                    if count > 1024 || index == 0 || index > count {
                        return Err(ScanError::Invalid);
                    }
                    let dir = directory.ok_or(ScanError::MissingVolume)?;
                    let stem = &filename[..filename.len() - 4];
                    let base = if index == 1 {
                        stem
                    } else {
                        stem.strip_suffix(&index.to_string())
                            .ok_or(ScanError::MissingVolume)?
                    };
                    if base.is_empty() {
                        return Err(ScanError::Invalid);
                    }
                    let paths = if let Some(list) = image_override(path, "swm")? {
                        if list.len() != usize::from(count) {
                            return Err(ScanError::MissingVolume);
                        }
                        list
                    } else {
                        let mut names = std::collections::HashMap::new();
                        for (i, item) in dir.names().map_err(|_| ScanError::Io)?.enumerate() {
                            control.check()?;
                            if i >= 100_000 {
                                return Err(ScanError::Limit);
                            }
                            let item = item.map_err(|_| ScanError::Io)?;
                            if let Some(name) = item.to_str()
                                && name.to_ascii_lowercase().ends_with(".swm")
                            {
                                let key = name.to_ascii_lowercase();
                                if names.insert(key, dir.path().join(item)).is_some() {
                                    return Err(ScanError::Invalid);
                                }
                            }
                        }
                        let mut paths = vec![];
                        for n in 1..=count {
                            let suffix = if n == 1 { String::new() } else { n.to_string() };
                            let path = names
                                .remove(&format!("{base}{suffix}.swm").to_ascii_lowercase())
                                .ok_or(ScanError::MissingVolume)?;
                            paths.push(path);
                        }
                        paths
                    };
                    let parts = image_parts(&dir, paths, filename, &version, control)?;
                    for (part, n) in parts.iter().zip(1..=count) {
                        let mut other = [0u8; 44];
                        open_companion(part.external.as_deref().unwrap_or(&dir), &part.path)?
                            .read_exact(&mut other)
                            .map_err(|_| ScanError::Invalid)?;
                        if other[..40] != header[..40]
                            || other[40..42] != n.to_le_bytes()
                            || other[42..] != header[42..]
                        {
                            return Err(ScanError::Invalid);
                        }
                    }
                    let name = parts[0].path.clone();
                    let source = Self::split_source(parts, name, dir);
                    source.validate()?;
                    return Ok(source);
                }
            }
        }
        if magic == *b"EGGA"
            && let Some((parts, name)) =
                egg::volumes(filename, &mut file, &version, directory.as_ref(), control)?
        {
            let source = Self::split_source(parts, name, directory.ok_or(ScanError::Io)?);
            source.validate()?;
            return Ok(source);
        }
        if let Some((parts, name)) = alz::volumes(
            filename,
            &magic,
            &mut file,
            &version,
            directory.as_ref(),
            control,
        )? {
            let source = Self::split_source(parts, name, directory.ok_or(ScanError::Io)?);
            source.validate()?;
            return Ok(source);
        }
        if let Some((parts, name)) = pea::volumes(filename, &version, directory.as_ref(), control)?
        {
            let source = Self::split_source(parts, name, directory.ok_or(ScanError::Io)?);
            source.validate()?;
            return Ok(source);
        }
        if let Some(paths) = rar_volumes(path, &magic, directory.as_ref(), control)? {
            let directory = directory.ok_or(ScanError::Io)?;
            let name = paths.first().ok_or(ScanError::MissingVolume)?.clone();
            let parts = admit_parts(&directory, paths, filename, &version, control)?;
            let source = Self::split_source(parts, name, directory);
            source.validate()?;
            return Ok(source);
        }
        let (base, width, pkzip) = if let Some((base, ext)) = filename.rsplit_once('.') {
            if numbered_volume_name(filename).is_some() {
                (base.to_owned(), 3, false)
            } else if (ext.len() >= 3
                && matches!(ext.as_bytes().first(), Some(b'z' | b'Z'))
                && ext[1..].bytes().all(|b| b.is_ascii_digit()))
                || (lower.ends_with(".zip")
                    && xdzip_codec_zip::split::end_disk(&mut file).map_or(true, |disk| disk > 0))
            {
                (base.to_owned(), 2, true)
            } else {
                return Ok(Self::new(file, path.into(), version));
            }
        } else {
            return Ok(Self::new(file, path.into(), version));
        };
        let directory = directory.ok_or(ScanError::Io)?;
        let prefix = if pkzip {
            format!("{}.z", base.to_ascii_lowercase())
        } else {
            format!("{}.", base.to_ascii_lowercase())
        };
        let mut numbered = std::collections::BTreeMap::new();
        let mut final_part = None;
        for (scanned, item) in directory.names().map_err(|_| ScanError::Io)?.enumerate() {
            control.check()?;
            if scanned >= 100_000 {
                return Err(ScanError::Limit);
            }
            let item = item.map_err(|_| ScanError::Io)?;
            let Some(name) = item.to_str() else {
                continue;
            };
            let folded = name.to_ascii_lowercase();
            if pkzip && folded == format!("{}.zip", base.to_ascii_lowercase()) {
                if final_part.replace(directory.path().join(&item)).is_some() {
                    return Err(ScanError::Invalid);
                }
            } else if let Some(ext) = folded.strip_prefix(&prefix) {
                if ext.len() < width || !ext.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let number = ext.parse::<usize>().map_err(|_| ScanError::Limit)?;
                if number == 0 || number > 1024 || ext != format!("{number:0width$}") {
                    return Err(ScanError::Invalid);
                }
                if numbered
                    .insert(number, directory.path().join(&item))
                    .is_some()
                {
                    return Err(ScanError::Invalid);
                }
            }
        }
        if numbered.is_empty()
            && lower.ends_with(".zip")
            && xdzip_codec_zip::split::end_disk(&mut file).is_err()
        {
            return Ok(Self::new(file, path.into(), version));
        }
        if numbered.is_empty()
            || numbered.len() > 1024
            || *numbered.last_key_value().unwrap().0 != numbered.len()
        {
            return Err(ScanError::MissingVolume);
        }
        let mut paths: Vec<_> = numbered.into_values().collect();
        if pkzip {
            paths.push(final_part.ok_or(ScanError::MissingVolume)?);
        }
        if paths.len() > 1024 {
            return Err(ScanError::Limit);
        }
        let parts = admit_parts(&directory, paths, filename, &version, control)?;
        let name = directory
            .path()
            .join(if pkzip { format!("{base}.zip") } else { base });
        let mut source = Self::split_source(parts, name, directory);
        if pkzip {
            let lengths = source
                .parts
                .iter()
                .map(|p| p.version.length)
                .collect::<Vec<_>>();
            source.tail = Some(std::sync::Arc::new(xdzip_codec_zip::split::normalize(
                &mut source,
                &lengths,
                control,
            )?));
        }
        source.validate()?;
        source.position = 0;
        Ok(source)
    }
    fn split_source(parts: Vec<Part>, name: PathBuf, directory: VolumeDirectory) -> Self {
        Self {
            lengths: parts.iter().map(|p| p.length).collect(),
            cab_names: None,
            parts,
            cached: None,
            volume_directory: Some(Arc::new(directory)),
            split: true,
            name,
            position: 0,
            tail: None,
            wim_images: None,
            wim_pages: vec![],
            filename_encoding: None,
            ancestors: Vec::new(),
            parent_entry: 0,
        }
    }
    pub fn validate(&self) -> Result<(), ScanError> {
        // Reopen read-only to compare handle identities, not path timestamps alone.
        // Failure to reopen or inspect also invalidates the old snapshot.
        let version = |file: &File| SourceVersion::read(file).map_err(|_| ScanError::SourceChanged);
        if let Some(directory) = &self.volume_directory {
            directory.validate().map_err(|_| ScanError::SourceChanged)?;
        }
        if let Some((index, file)) = &self.cached
            && version(file)? != self.parts[*index].version
        {
            return Err(ScanError::SourceChanged);
        }
        for part in &self.ancestors {
            let file = xdzip_io::open_regular_readonly(&part.path)
                .map_err(|_| ScanError::SourceChanged)?;
            if version(&file)? != part.version {
                return Err(ScanError::SourceChanged);
            }
        }
        for part in &self.parts {
            let current = self
                .reopen_part(part)
                .map_err(|_| ScanError::SourceChanged)?;
            if version(&current)? != part.version {
                return Err(ScanError::SourceChanged);
            }
        }
        Ok(())
    }
    /// Independent input cursor, checked against the original immutable scan.
    pub fn fork(&self) -> Result<Self, ScanError> {
        self.validate()?;
        let source = Self {
            parts: self.parts.clone(),
            lengths: self.lengths.clone(),
            cab_names: self.cab_names.clone(),
            cached: None,
            volume_directory: self.volume_directory.clone(),
            split: self.split,
            name: self.name.clone(),
            position: 0,
            tail: self.tail.clone(),
            wim_images: self.wim_images.clone(),
            wim_pages: self.wim_pages.clone(),
            filename_encoding: self.filename_encoding,
            ancestors: self.ancestors.clone(),
            parent_entry: self.parent_entry,
        };
        source.validate()?;
        Ok(source)
    }
    pub fn file(&mut self) -> &mut Self {
        self
    }
    pub(crate) fn set_filename_encoding(&mut self, encoding: Option<&'static str>) {
        self.filename_encoding = encoding;
    }
    // Keep parent volumes protected even in a task that outlives the browser page.
    pub(crate) fn protect_parents(&mut self, parent: &Self) {
        self.ancestors.extend_from_slice(&parent.parts);
        self.ancestors.extend_from_slice(&parent.ancestors);
    }
    pub(crate) fn nested(&self) -> bool {
        !self.ancestors.is_empty()
    }
    pub fn identities(&self) -> Result<Vec<xdzip_io::FileIdentity>, ScanError> {
        Ok(self
            .parts
            .iter()
            .chain(&self.ancestors)
            .map(|p| p.version.protected_identity)
            .collect())
    }
    pub fn protected_paths(&self) -> impl Iterator<Item = &Path> {
        self.parts
            .iter()
            .chain(&self.ancestors)
            .map(|part| part.path.as_path())
    }
    pub fn is_read_only(&self) -> Result<bool, ScanError> {
        let part = &self.parts[0];
        let file = self
            .reopen_part(part)
            .map_err(|_| ScanError::SourceChanged)?;
        if SourceVersion::read(&file)? != part.version {
            return Err(ScanError::SourceChanged);
        }
        Ok(file
            .metadata()
            .map_err(|_| ScanError::Io)?
            .permissions()
            .readonly())
    }
    #[cfg(windows)]
    pub fn origin_zone(&self) -> Result<Option<xdzip_io::OriginZone>, ScanError> {
        let mut zone = None;
        for part in &self.parts {
            let file = self
                .reopen_part(part)
                .map_err(|_| ScanError::SourceChanged)?;
            if SourceVersion::read(&file)? != part.version {
                return Err(ScanError::SourceChanged);
            }
            zone = zone.max(xdzip_io::OriginZone::read(&file).map_err(|_| ScanError::Io)?);
        }
        Ok(zone)
    }
    pub fn retained_bytes(&self) -> usize {
        self.parts
            .iter()
            .chain(&self.ancestors)
            .map(|p| std::mem::size_of::<Part>() + p.path.as_os_str().len() * 2)
            .sum::<usize>()
            + self.tail.as_ref().map_or(0, |t| t.bytes.capacity())
            + self.cab_names.as_ref().map_or(0, |names| {
                names.iter().map(Vec::capacity).sum::<usize>()
                    + names.capacity() * std::mem::size_of::<Vec<u8>>()
            })
    }
    pub fn length(&self) -> u64 {
        self.tail.as_ref().map_or_else(
            || self.parts.last().map_or(0, |p| p.start + p.length),
            |t| t.start + t.bytes.len() as u64,
        )
    }
    pub fn name(&self) -> &str {
        source_name(&self.name)
    }
    pub fn display_path(&self) -> &std::path::Path {
        &self.name
    }
    pub(crate) fn retry_versions(&self) -> Vec<SourceVersion> {
        self.parts
            .iter()
            .chain(&self.ancestors)
            .map(|p| p.version.clone())
            .collect()
    }
    pub(crate) fn retry_encoding(&self) -> Option<&'static str> {
        self.filename_encoding
    }
    pub fn group_key(&self) -> String {
        self.parts
            .iter()
            .map(|part| format!("{:?}", part.version.protected_identity))
            .collect::<Vec<_>>()
            .join(":")
    }
    /// Only plain numbered byte streams have an unambiguous split limit.
    pub(crate) fn numbered_edit_limit(&self) -> Result<u64, &'static str> {
        if self.nested() || self.tail.is_some() || self.parts.len() < 2 {
            return Err("unsupported_feature");
        }
        let group = self
            .name
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("unsafe_name")?;
        let limit = self.parts[0].length;
        for (index, part) in self.parts.iter().enumerate() {
            let name = part
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("unsafe_name")?;
            if part.offset != 0
                || part.length != part.version.length
                || part.length == 0
                || part.length > limit
                || (index + 1 < self.parts.len() && part.length != limit)
                || numbered_volume_name(name)
                    .is_none_or(|(base, _)| !base.eq_ignore_ascii_case(group))
            {
                return Err("unsupported_feature");
            }
        }
        Ok(limit)
    }
    /// Re-enumerate reserved siblings because appending a volume does not
    /// change any previously opened file.
    pub(crate) fn edit_volume_limit(
        &self,
        cancel: &xdzip_codec_api::Cancellation,
    ) -> Result<u64, &'static str> {
        let limit = self.numbered_edit_limit()?;
        let group = self
            .name
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("unsafe_name")?;
        let directory = self
            .volume_directory
            .as_ref()
            .ok_or("unsupported_feature")?;
        let mut expected = self
            .parts
            .iter()
            .filter_map(|p| p.path.file_name()?.to_str())
            .collect::<std::collections::BTreeSet<_>>();
        for (index, item) in directory.names().map_err(|_| "source_changed")?.enumerate() {
            cancel.check().map_err(|_| "cancelled")?;
            if index >= 100_000 {
                return Err("resource_limit");
            }
            let item = item.map_err(|_| "source_changed")?;
            if let Some(name) = item.to_str()
                && numbered_volume_name(name)
                    .is_some_and(|(base, _)| base.eq_ignore_ascii_case(group))
                && !expected.remove(name)
            {
                return Err("source_changed");
            }
        }
        if !expected.is_empty() {
            return Err("source_changed");
        }
        self.validate().map_err(|_| "source_changed")?;
        Ok(limit)
    }

    pub fn is_split(&self) -> bool {
        self.split
    }
    pub fn is_alz_split(&self) -> bool {
        self.is_offset_split("alz")
    }

    pub fn is_egg_split(&self) -> bool {
        self.is_offset_split("egg")
    }

    pub fn is_pea_split(&self) -> bool {
        self.split
            && self
                .name
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(pea::is_first)
    }

    fn is_offset_split(&self, extension: &str) -> bool {
        self.parts.get(1).is_some_and(|part| part.offset != 0)
            && self
                .name
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    }
}
impl xdzip_codec_api::ReadSource for Source {
    fn wim_pages(&self) -> &[xdzip_codec_api::WimPage] {
        &self.wim_pages
    }
    fn wim_images(&self) -> Option<&[u32]> {
        self.wim_images.as_deref()
    }
    fn filename_encoding(&self) -> Option<&'static str> {
        self.filename_encoding
    }
    fn source_name_hint(&self) -> Option<&str> {
        self.name.file_name()?.to_str()
    }
    fn volume_lengths(&self) -> Option<&[u64]> {
        (self.split || self.cab_names.is_some()).then_some(self.lengths.as_slice())
    }
    fn volume_names(&self) -> Option<&[Vec<u8>]> {
        self.cab_names.as_deref()
    }
}
/// Resolve only conventional adjacent RAR volume names; every opened part remains host-owned.
fn rar_volumes(
    path: &std::path::Path,
    marker: &[u8; 4],
    directory: Option<&VolumeDirectory>,
    control: &xdzip_codec_api::Cancellation,
) -> Result<Option<Vec<PathBuf>>, ScanError> {
    let Some(filename) = path.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let lower = filename.to_ascii_lowercase();
    let part = lower
        .strip_suffix(".rar")
        .and_then(|s| s.rsplit_once(".part"))
        .filter(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    let legacy = lower.rsplit_once('.').filter(|(_, e)| {
        e.len() == 3
            && matches!(e.as_bytes()[0], b'r'..=b'z')
            && e[1..].bytes().all(|b| b.is_ascii_digit())
    });
    if part.is_none() && legacy.is_none() && !lower.ends_with(".rar") {
        return Ok(None);
    }
    let base = part
        .map(|(b, _)| b)
        .or_else(|| legacy.map(|(b, _)| b))
        .unwrap_or_else(|| lower.strip_suffix(".rar").unwrap());
    // PKZIP uses .zNN too. Only a real RAR marker can claim that overlapping spelling.
    if legacy.is_some_and(|(_, ext)| ext.starts_with('z')) && !matches!(marker, b"Rar!" | b"RE~^") {
        return Ok(None);
    }
    let width = part.map_or(0, |(_, n)| n.len());
    let directory = directory.ok_or(ScanError::Io)?;
    let mut found = std::collections::BTreeMap::new();
    for (count, item) in directory.names().map_err(|_| ScanError::Io)?.enumerate() {
        control.check()?;
        if count >= 100_000 {
            return Err(ScanError::Limit);
        }
        let item = item.map_err(|_| ScanError::Io)?;
        let Some(name) = item.to_str().map(|n| n.to_ascii_lowercase()) else {
            continue;
        };
        let index = if width != 0 {
            name.strip_prefix(&format!("{base}.part"))
                .and_then(|s| s.strip_suffix(".rar"))
                .filter(|s| s.len() >= width && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|n| n.checked_sub(1))
        } else if name == format!("{base}.rar") {
            Some(0)
        } else {
            name.strip_prefix(&format!("{base}."))
                .filter(|s| {
                    s.len() == 3
                        && matches!(s.as_bytes()[0], b'r'..=b'z')
                        && s[1..].bytes().all(|b| b.is_ascii_digit())
                })
                .and_then(|s| {
                    s[1..]
                        .parse::<usize>()
                        .ok()
                        .map(|n| (s.as_bytes()[0] - b'r') as usize * 100 + n + 1)
                })
        };
        if let Some(index) = index {
            if index >= 1024 {
                return Err(ScanError::Limit);
            }
            if found.insert(index, directory.path().join(&item)).is_some() {
                return Err(ScanError::Invalid);
            }
        }
    }
    if width == 0 && legacy.is_none() && found.len() == 1 {
        return Ok(None);
    }
    if found.is_empty() || found.last_key_value().unwrap().0 + 1 != found.len() {
        return Err(ScanError::MissingVolume);
    }
    Ok(Some(found.into_values().collect()))
}
impl Read for Source {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() || self.position >= self.length() {
            return Ok(0);
        }
        if let Some(tail) = &self.tail
            && self.position >= tail.start
        {
            let at = (self.position - tail.start) as usize;
            let n = output.len().min(tail.bytes.len() - at);
            output[..n].copy_from_slice(&tail.bytes[at..at + n]);
            self.position += n as u64;
            return Ok(n);
        }
        let at = self
            .parts
            .partition_point(|p| p.start <= self.position)
            .saturating_sub(1);
        if self.cached.as_ref().is_none_or(|(index, _)| *index != at) {
            self.cached = None;
            let file = self.reopen_part(&self.parts[at])?;
            if SourceVersion::read(&file).map_err(io::Error::other)? != self.parts[at].version {
                return Err(io::Error::other("source_changed"));
            }
            self.cached = Some((at, file));
        }
        let part = &self.parts[at];
        let offset = self.position - part.start;
        let mut n = output.len().min((part.length - offset) as usize);
        if let Some(tail) = &self.tail {
            n = n.min((tail.start - self.position) as usize);
        }
        let file = &mut self.cached.as_mut().expect("opened current volume").1;
        file.seek(SeekFrom::Start(part.offset + offset))?;
        let n = file.read(&mut output[..n])?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "source_changed",
            ));
        }
        self.position += n as u64;
        Ok(n)
    }
}
impl Seek for Source {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let next = match pos {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(n) => i128::from(self.position) + i128::from(n),
            SeekFrom::End(n) => i128::from(self.length()) + i128::from(n),
        };
        self.position = u64::try_from(next)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid seek"))?;
        Ok(self.position)
    }
}
#[cfg(all(test, unix))]
impl std::os::fd::AsRawFd for Source {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        std::os::fd::AsRawFd::as_raw_fd(&self.cached.as_ref().expect("opened regular source").1)
    }
}
fn source_name(path: &std::path::Path) -> &str {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("archive");
    let stem = if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("gz"))
        && stem.to_ascii_lowercase().ends_with(".tar")
    {
        &stem[..stem.len() - 4]
    } else {
        stem
    };
    let stem = if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("rar"))
    {
        stem.rsplit_once(".part")
            .filter(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
            .map_or(stem, |(base, _)| base)
    } else {
        stem
    };
    // A wrapper ending in .app is treated as an application bundle by Finder,
    // even though the actual application is inside that wrapper.
    let stem = if stem
        .get(stem.len().saturating_sub(4)..)
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(".app"))
    {
        &stem[..stem.len() - 4]
    } else {
        stem
    };
    if stem.is_empty() { "archive" } else { stem }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compound_suffixes_use_the_same_nonempty_folder_as_the_ui_intent() {
        for (input, expected) in [
            ("归档.tar.gz", "归档"),
            ("归档.TAR.GZ", "归档"),
            ("archive.tgz", "archive"),
            ("archive.tar", "archive"),
            ("archive.zip", "archive"),
            ("xdzip-0.1.2-macos-arm64.app.zip", "xdzip-0.1.2-macos-arm64"),
            ("示例.APP.ZIP", "示例"),
            ("中文.zip", "中文"),
            ("示例.app.tar.gz", "示例"),
            (".app.zip", "archive"),
            ("archive.application.zip", "archive.application"),
            ("archive.7z", "archive"),
            ("archive.part01.rar", "archive"),
            (".tar.gz", "archive"),
        ] {
            assert_eq!(source_name(std::path::Path::new(input)), expected);
        }
    }

    #[test]
    fn native_volume_resolution_preserves_boundaries_and_protects_every_part() {
        use xdzip_codec_api::ReadSource;
        let root = std::env::temp_dir().join(format!(
            "xdzip-native-volumes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        for names in [
            ["data.7z.001", "data.7z.002"],
            ["new.part01.rar", "new.part02.rar"],
            ["old.rar", "old.r00"],
        ] {
            std::fs::write(root.join(names[0]), b"first").unwrap();
            std::fs::write(root.join(names[1]), b"second").unwrap();
            let mut source = Source::open(&root.join(names[1]), &Default::default()).unwrap();
            assert!(source.is_split());
            assert_eq!(source.volume_lengths(), Some(&[5, 6][..]));
            assert_eq!(source.identities().unwrap().len(), 2);
            let mut bytes = Vec::new();
            source.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, b"firstsecond");
            std::fs::write(root.join(names[0]), b"changed first volume").unwrap();
            assert_eq!(source.validate(), Err(ScanError::SourceChanged));
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn image_parts_are_ordered_bounded_and_revalidated() {
        let root = std::env::temp_dir().join(format!(
            "xdzip-image-parts-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let cancel = Default::default();
        let mut h = [0u8; 208];
        h[..8].copy_from_slice(b"MSWIM\0\0\0");
        h[24] = 42;
        h[40] = 1;
        h[42] = 2;
        std::fs::write(root.join("boot.swm"), h).unwrap();
        let last = root.join("boot2.swm");
        assert!(matches!(
            Source::open(&root.join("boot.swm"), &cancel),
            Err(ScanError::MissingVolume)
        ));
        h[40] = 2;
        std::fs::write(&last, h).unwrap();
        let mut swm = Source::open(&last, &cancel).unwrap();
        let mut head = [0u8; 41];
        swm.read_exact(&mut head).unwrap();
        assert_eq!(head[40], 1);
        assert_eq!(swm.length(), 416);
        std::fs::write(&last, [0; 210]).unwrap();
        assert_eq!(swm.validate(), Err(ScanError::SourceChanged));
        drop(swm);
        h[24] ^= 1;
        std::fs::write(&last, h).unwrap();
        assert!(matches!(
            Source::open(&last, &cancel),
            Err(ScanError::Invalid)
        ));
        let mut g = [0u8; 513];
        g[..8].copy_from_slice(&[254, 239, 1, 6, 1, 2, 3, 4]);
        let primary = root.join("test.gho");
        std::fs::write(&primary, g).unwrap();
        g[2] = 9;
        g[512] = 42;
        std::fs::write(root.join("test002.ghs"), g).unwrap();
        assert!(matches!(
            Source::open(&primary, &cancel),
            Err(ScanError::MissingVolume)
        ));
        g[512] = 21;
        std::fs::write(root.join("test001.ghs"), g).unwrap();
        let mut ghost = Source::open(&root.join("test002.ghs"), &cancel).unwrap();
        assert!(ghost.name.ends_with("test.gho"));
        ghost.seek(SeekFrom::Start(512)).unwrap();
        let mut tail = vec![];
        ghost.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, [0, 21, 42]);
        drop(ghost);
        for i in 1..=2 {
            g[4] = 1 + i;
            g[8..16].copy_from_slice(&(512 + u64::from(i)).to_le_bytes());
            g[512] = i;
            std::fs::write(root.join(format!("test{i:03}.ghs")), g).unwrap();
        }
        let mut ghost = Source::open(&primary, &cancel).unwrap();
        ghost.seek(SeekFrom::Start(512)).unwrap();
        let mut tail = vec![];
        ghost.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, [0, 1, 2]);
        drop(ghost);
        g[8] ^= 1;
        std::fs::write(root.join("test002.ghs"), g).unwrap();
        assert!(matches!(
            Source::open(&primary, &cancel),
            Err(ScanError::Invalid)
        ));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn native_volume_gaps_fail_before_format_decoding() {
        let root = std::env::temp_dir().join(format!(
            "xdzip-native-volume-gaps-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        for names in [
            ["data.7z.001", "data.7z.003"],
            ["new.part1.rar", "new.part3.rar"],
            ["old.rar", "old.r01"],
        ] {
            for name in names {
                std::fs::write(root.join(name), b"volume").unwrap();
            }
            assert!(matches!(
                Source::open(&root.join(names[1]), &Default::default()),
                Err(ScanError::MissingVolume)
            ));
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    #[allow(unsafe_code)]
    fn replaced_source_and_special_aliases_are_rejected_without_blocking() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::symlink;
        use std::process::{Command, Stdio};

        const VARIABLE: &str = "XDZIP_OWNED_SPECIAL_SOURCE";
        if let Some(root) = std::env::var_os(VARIABLE) {
            let root = PathBuf::from(root);
            let path = root.join("source.zip");
            let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/zip/normal.zip");
            let original = std::fs::read(fixture).unwrap();
            std::fs::write(&path, &original).unwrap();
            let archive = crate::Archive::open(&path, &Default::default()).unwrap();
            let alias = root.join("alias.zip");
            symlink(&path, &alias).unwrap();
            let alias_archive = crate::Archive::open(&alias, &Default::default()).unwrap();
            assert_eq!(archive.len(), alias_archive.len());
            let source = archive.source;
            source.validate().unwrap();
            source.fork().unwrap();
            std::fs::rename(&path, root.join("original.zip")).unwrap();
            let raw = CString::new(path.as_os_str().as_bytes()).unwrap();
            // SAFETY: a valid NUL-terminated path under the owned fixture.
            assert_eq!(unsafe { libc::mkfifo(raw.as_ptr(), 0o600) }, 0);
            assert!(xdzip_io::open_regular_readonly(&path).is_err());
            assert_eq!(source.validate(), Err(ScanError::SourceChanged));
            assert!(matches!(source.fork(), Err(ScanError::SourceChanged)));
            assert!(matches!(
                crate::Archive::open(&path, &Default::default()),
                Err(ScanError::Io)
            ));
            assert!(xdzip_io::open_regular_readonly(&alias).is_err());
            assert!(matches!(
                crate::Archive::open(&alias, &Default::default()),
                Err(ScanError::Io)
            ));
            assert_eq!(std::fs::read(root.join("original.zip")).unwrap(), original);
            return;
        }
        let root = std::env::temp_dir().join(format!(
            "xdzip-source-fifo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        // A regression must fail in bounded time rather than hanging the test
        // runner on FIFO open. The child can be killed without leaking a thread.
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "source::tests::replaced_source_and_special_aliases_are_rejected_without_blocking",
            ])
            .env(VARIABLE, &root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            status.is_some_and(|status| status.success()),
            "special source rejected within deadline"
        );
    }
}
