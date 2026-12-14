# Owned ALZ encryption fixture

`zipcrypto-store-deflate.alz` contains two members, Store and raw Deflate. Each decodes to 50 repetitions of the ASCII text `ALZ ZipCrypto fixture` with no separators. The fixture password is `fixture-password`.

7-Zip 26.06 generated the streams using `-tzip -mem=ZipCrypto -mm=Copy` and `-tzip -mem=ZipCrypto -mm=Deflate`. The ALZ container was constructed from the public ALZ format document. Each local record has descriptor `0x41` and contains the 12-byte verifier followed by the ciphertext. Its packed size excludes the verifier. The two local records are followed by a 16-byte central header and the four-byte end marker.

Ubuntu `unalz` 0.65-9 listed the archive and extracted both files using `unalz -pwd fixture-password -d output zipcrypto-store-deflate.alz`. Both files matched the input byte for byte.

`bzip2.alz` contains two ALZ method 1 members, one plain and one using
ZipCrypto with the same fixture password. Each contains two DLZ blocks.
Python's standard BZip2 encoder supplies the compressed blocks, and
`scripts/generate-alz-bzip2-fixture.py` applies the ALZ framing. The
independent `unalz` 0.2.1 extractor reads both files byte for byte.

The generator's `--split-dir` option splits this same wire stream into
`split.alz`, `split.a00` and `split.a01`. The first boundary crosses a
local-header signature. The second crosses ZipCrypto data.
`unalz` 0.2.1 extracted both complete members from the volume set.
