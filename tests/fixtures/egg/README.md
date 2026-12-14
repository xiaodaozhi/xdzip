# Owned EGG encryption fixture

`zipcrypto-aes.egg` has one Store entry and one raw Deflate entry for each of ZipCrypto, AES-128 and AES-256. Each decodes to 64 repetitions of the ASCII bytes `EGG encryption fixture.` with no separators. The fixture password is `fixture-password`.

7-Zip 26.06 wrote the data using `-tzip`, `-mm=Copy` or `-mm=Deflate`, and `-mem=ZipCrypto`, `-mem=AES128` or `-mem=AES256`. The public EGG format document was used to construct each complete EGG file record from the corresponding ciphertext, verifier and authentication tag. AES tags are carried in the encryption subheader. The block CRC is the CRC-32 of the original plaintext.

ESTsoft's UnEGG reference module, called through its public password and extraction callbacks, extracted all six files. The output was checked byte for byte against the input.
