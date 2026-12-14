# Owned PEA files

`checks/` contains deterministic PEA 1.6 archives covering all 13 published
plain integrity algorithms. Each contains `dir/`, `dir/bytes.txt` with
`abc` repeated 70 times, and an empty `empty.bin`. The samples alternate
PCOMPRESS0 and PCOMPRESS1 with a 128-byte block buffer. Tags cover all three
levels except for the CRC-64/WE sample, which isolates object checks. Python's
standard library, OpenSSL Whirlpool and the nonreflected ECMA CRC polynomial
produce the tags independently of the Rust decoder.

`scripts/generate-pea-fixtures.py` builds the three PEA 1.6 archives with
PeaZip 11.5.0. Each contains a two-block file, a short compressed file and an
empty file. The two-block file contains 1 MiB of ASCII `A` followed by the
251 byte values from 0 to 250. The second block uses raw fallback. The
short file contains `PEA block fixture\n` repeated 40 times.

The generator replaces physical input paths and metadata with fixed
archive paths under `C:\XDZipFixture\inputs`. After this change, the
official PEA extractor reads all three files and matches the original
input bytes. No private paths or reference executables are included.

The seven `fixture-*.pea` files wrap the same records from `pcompress1.pea`
with the PEA 1.x single-cipher stream profile. The password is
`fixture-password`. The fixed salts comprise 12 consecutive bytes per
profile, starting with 0, 12, 24, 36, 48, 60 and 72 for HMAC, EAX, TF, SP,
EAX256, TF256 and SP256 respectively. libgcrypt 1.10 generated the encrypted
payload and authentication tags. PeaZip 11.5.0 can independently extract
each fixture to the same three files.

The `fixture-keyfile-*.pea` samples use the same three files with AES-256
EAX, the AES/Twofish/Serpent PBKDF2 cascade, and AES-128 CTR with HMAC-SHA1.
The 2048 key-file bytes repeat values 0 through 250 from the start. EAX and
the cascade use `fixture-password`. The HMAC sample uses the Pea UI's
key-file-only passphrase `default`. libgcrypt supplies key derivation and
the ciphers. Each sample keeps the same fixed paths as `pcompress1.pea`.

The `fixture-{tri,sri,hri}*.pea` cases reuse these three files with all
documented EAX cascade orders and PBKDF2, scrypt or hybrid derivation. The
numeric suffix is the work level. The password remains `fixture-password`.
The SHA-256 of the ASCII string `XDZip PEA <index>-<layer>` supplies the
first 12 salt bytes, using zero-based indices in control byte order and
placing the extra scrypt level 1 sample last. libgcrypt supplies EAX and
the Whirlpool PBKDF2 primitive, and OpenSSL supplies scrypt.
