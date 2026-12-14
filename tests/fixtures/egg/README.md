# Owned EGG encryption fixture

`zipcrypto-aes.egg` has one Store entry and one raw Deflate entry for each of ZipCrypto, AES-128 and AES-256. Each decodes to 64 repetitions of the ASCII bytes `EGG encryption fixture.` with no separators. The fixture password is `fixture-password`.

7-Zip 26.06 wrote the data using `-tzip`, `-mm=Copy` or `-mm=Deflate`, and `-mem=ZipCrypto`, `-mem=AES128` or `-mem=AES256`. The public EGG format document was used to construct each complete EGG file record from the corresponding ciphertext, verifier and authentication tag. AES tags are carried in the encryption subheader. The block CRC is the CRC-32 of the original plaintext.

ESTsoft's UnEGG reference module, called through its public password and extraction callbacks, extracted all six files. The output was checked byte for byte against the input.

The project-owned `bzip2.egg`, `lzma.egg`, and `aes-compressed.egg` inputs use Python's BZip2 and LZMA encoders and the plaintext `EGG compression method audit\n` repeated 128 times per member. The encrypted blocks reuse 7-Zip 26.06 WinZip AES-256 Store payloads around the compressed bytes. ESTsoft UnEGG independently extracted each specimen and the output matched the plaintext in full. The reference executable stays in the local toolchain.

`scripts/generate-egg-lea-fixture.py` writes `lea.egg` with LEA-128 and LEA-256 members for Store, Deflate, BZip2, and LZMA. Each member contains `EGG LEA interoperability input.\n` repeated 64 times. The test password is `fixture-password`. [UnEgg at 9929009c](https://github.com/alkegi/unegg/tree/9929009ca4d010e8cd88bb796f7a1868162026d4) independently extracted and verified all eight plaintext files. The test package uses deterministic salts and remains separate from production encryption.

`scripts/generate-egg-multiblock-fixture.py` builds `multiblock.egg` with
Store, Deflate, BZip2, LZMA and AZO blocks in each of two files. The AZO
stream combines a stored block with an x86 CALL operand and a range-coded
block containing one literal and an overlapping match.
One file uses LEA-256 with a single ciphertext tag and the same fixture
password. UnEgg at 9929009c extracted both files byte for byte.

The generator's `--split-dir` option writes three EGG volumes for this
same archive. The first boundary is inside plain AZO bytes, and the
second is inside encrypted bytes. The fixed volume IDs link both ways.

`scripts/generate-egg-solid-fixtures.py` builds unencrypted solid EGG
fixtures with different file, compressed-fragment and CRC boundaries.
It covers an empty file and a directory as well as Store, Deflate, BZip2,
concatenated BZip2 members, LZMA and AZO. The optional large fixture is
for local verification of extraction above the cache threshold.

With `--seven-zip`, the solid fixture generator also creates six encrypted
groups. 7-Zip 26.06 produces the ZipCrypto and AES-128/256 ciphertext
around Store records, while the LEA vectors use the project-owned fixture
encoder. The mixed group uses AES-128 and LEA-256 for different portions
of one raw Deflate stream. The password is `fixture-password`. UnEgg at
9929009c can extract all six groups and can select the earlier member even
when the only encryption header belongs to a later member.

`scripts/generate-egg-filename-fixture.py` builds `filenames.egg` with
declared Shift-JIS, CP949 and UTF-8 names. The Shift-JIS entry contains
a multibyte character ending in byte `0x5c` and refers to a folder ID
that appears later in the archive. The pinned independent UnEgg extractor
preserves the three paths and matches the complete payload bytes.
