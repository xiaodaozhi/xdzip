//! Prefix matches are hints about a container, never proof of valid or safe contents.

/// A recognized signature, common compatible suffixes, and eligibility for ZIP sampling.
pub struct Signature {
    /// Container or stream label.
    pub label: &'static str,
    /// Compatible filename endings, including wrapper formats.
    pub extensions: &'static [&'static str],
    /// Often already encoded.
    pub compressed: bool,
}

/// Match only explicit binary signatures. No fallback based on the filename.
pub fn identify(b: &[u8]) -> Option<Signature> {
    let (label, extensions, compressed): (&str, &[&str], bool) =
        if b.starts_with(b"\x89PNG\r\n\x1a\n") {
            ("PNG", &["png", "apng"], true)
        } else if b.starts_with(b"\xff\xd8\xff") {
            ("JPEG", &["jpeg", "jpg", "jpe", "jfif"], true)
        } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
            ("GIF", &["gif"], true)
        } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
            ("WebP", &["webp"], true)
        } else if b.get(4..8) == Some(b"ftyp") && b.len() >= 12 {
            (
                "ISO BMFF",
                &[
                    "mp4", "mov", "m4a", "m4v", "avif", "heic", "heif", "3gp", "3g2",
                ],
                true,
            )
        } else if b.starts_with(b"\x1a\x45\xdf\xa3") {
            ("EBML", &["mkv", "webm", "mka"], true)
        } else if b.starts_with(b"fLaC") {
            ("FLAC", &["flac"], true)
        } else if b.starts_with(b"OggS") {
            ("Ogg", &["ogg", "ogv", "oga", "opus"], true)
        } else if b.starts_with(b"ID3") {
            ("ID3", &["mp3", "aac", "wav", "flac"], true)
        } else if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
            ("ZIP", ZIP_EXTENSIONS, true)
        } else if b.starts_with(b"7z\xbc\xaf\x27\x1c") {
            ("7z", &["7z", "cb7"], true)
        } else if b.starts_with(b"Rar!\x1a\x07") {
            ("RAR", &["rar", "cbr"], true)
        } else if b.starts_with(b"\x1f\x8b\x08") {
            ("GZIP", &["gz", "tgz", "gzip", "svgz"], true)
        } else if b.starts_with(b"\xfd7zXZ\x00") {
            ("XZ", &["xz", "txz"], true)
        } else if b.starts_with(b"BZh") {
            ("BZIP2", &["bz2", "tbz", "tbz2"], true)
        } else if b.starts_with(b"\x28\xb5\x2f\xfd") {
            ("Zstandard", &["zst", "zstd", "tzst"], true)
        } else if b.get(257..262) == Some(b"ustar") {
            ("TAR", &["tar", "ova"], false)
        } else if b.starts_with(b"%PDF-") {
            ("PDF", &["pdf"], false)
        } else if b.starts_with(b"MZ") && b.len() >= 64 {
            (
                "MZ",
                &["exe", "dll", "scr", "com", "sys", "ocx", "cpl"],
                false,
            )
        } else if b.starts_with(b"\x7fELF") {
            ("ELF", &["so", "o", "elf", "bin"], false)
        } else {
            return None;
        };
    Some(Signature {
        label,
        extensions,
        compressed,
    })
}

/// Common direct ZIP wrappers and compatible filename endings.
pub const ZIP_EXTENSIONS: &[&str] = &[
    "zip", "zipx", "jar", "war", "ear", "docx", "xlsx", "pptx", "docm", "xlsm", "pptm", "odt",
    "ods", "odp", "epub", "apk", "aab", "ipa", "xpi", "vsix", "nupkg", "whl", "kmz", "cbz", "msix",
    "appx", "crx",
];
