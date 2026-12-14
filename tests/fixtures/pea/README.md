# Owned PCOMPRESS files

`scripts/generate-pea-fixtures.py` builds the three PEA 1.6 archives with
PeaZip 11.5.0. Each contains a two-block file, a short compressed file and an
empty file. The two-block file contains 1 MiB of ASCII `A` followed by the
251 byte values from 0 to 250. The second block uses raw fallback. The
short file contains `PEA block fixture\n` repeated 40 times.

The generator replaces physical input paths and metadata with fixed
archive paths under `C:\XDZipFixture\inputs`. After this change, the
official PEA extractor reads all three files and matches the original
input bytes. No private paths or reference executables are included.
