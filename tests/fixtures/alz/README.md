# Owned ALZ encryption fixture

`zipcrypto-store-deflate.alz` contains two members, Store and raw Deflate. Each decodes to 50 repetitions of the ASCII text `ALZ ZipCrypto fixture` with no separators. The fixture password is `fixture-password`.

7-Zip 26.06 generated the streams using `-tzip -mem=ZipCrypto -mm=Copy` and `-tzip -mem=ZipCrypto -mm=Deflate`. The ALZ container was constructed from the public ALZ format document. Each local record has descriptor `0x41` and contains the 12-byte verifier followed by the ciphertext. Its packed size excludes the verifier. The two local records are followed by a 16-byte central header and the four-byte end marker.

Ubuntu `unalz` 0.65-9 listed the archive and extracted both files using `unalz -pwd fixture-password -d output zipcrypto-store-deflate.alz`. Both files matched the input byte for byte.
