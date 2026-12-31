//! Checked field reads shared by little-endian image formats.
use xdzip_codec_api::ScanError::{self, Invalid};
pub(super) type Result<T> = std::result::Result<T, ScanError>;
pub(super) fn span(b: &[u8], p: usize, n: usize) -> Result<&[u8]> {
    b.get(p..p.checked_add(n).ok_or(Invalid)?).ok_or(Invalid)
}
pub(super) fn u16le(b: &[u8], p: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(span(b, p, 2)?.try_into().unwrap()))
}
pub(super) fn u32le(b: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(span(b, p, 4)?.try_into().unwrap()))
}
pub(super) fn u64le(b: &[u8], p: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(span(b, p, 8)?.try_into().unwrap()))
}
pub(super) fn component(name: String) -> Result<String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', '\0'])
        || name.len() > 1024
    {
        return Err(Invalid);
    }
    Ok(name)
}
pub(super) fn utf16(b: &[u8]) -> Result<String> {
    if b.len() > 1024 || !b.len().is_multiple_of(2) {
        return Err(Invalid);
    }
    component(
        String::from_utf16(
            &b.as_chunks::<2>()
                .0
                .iter()
                .map(|a| u16::from_le_bytes([a[0], a[1]]))
                .collect::<Vec<_>>(),
        )
        .map_err(|_| Invalid)?,
    )
}
