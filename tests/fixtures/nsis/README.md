# Owned NSIS overlays

Ubuntu's NSIS 3.09-4 compiled a Unicode installer containing two owned files.
`docs/note.txt` contains `XDZip owned installer payload\n` repeated 128 times.
`random.bin` contains 817 bytes with value `(n * n + n) % 251` for each index `n`.
The script declared `SetOutPath "$INSTDIR\docs"` for the first file and
`SetOutPath "$INSTDIR"` for the second. The six variants used `SetCompressor`
with `zlib`, `bzip2` or `lzma`, with and without `/SOLID`.

The `.overlay` files start at the compiler's `firstheader` record and end just
before the installer CRC-32. They contain no executable stub. Rust tests add
an owned minimal PE header and recompute the CRC for that header. 7-Zip 26.06
independently checks and extracts the complete original installers.
