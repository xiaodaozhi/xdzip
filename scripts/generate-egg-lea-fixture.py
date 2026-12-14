#!/usr/bin/env python3
"""Build and independently check EGG LEA fixtures from fixed owned text."""
import argparse
import bz2
import hashlib
import hmac
import lzma
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
END = bytes.fromhex("2282e208")
PLAIN = b"EGG LEA interoperability input.\n" * 64
PASSWORD = b"fixture-password"
DELTA = (0xc3efe9db, 0x44626b02, 0x79e27c8a, 0x78df30ec,
         0x715ea49e, 0xc785da0a, 0xe04ef22a, 0xe5c40957)
MASK = (1 << 32) - 1


def roll(word, digits):
    digits %= 32
    word &= MASK
    return ((word << digits) | (word >> (32 - digits))) & MASK


def subkeys(key):
    values = list(struct.unpack("<" + "I" * (len(key) // 4), key))
    narrow = len(key) == 16
    result = []
    for turn in range(24 if narrow else 32):
        constant = DELTA[turn % len(values)]
        keys = []
        for index, shift in enumerate((1, 3, 6, 11) if narrow else (1, 3, 6, 11, 13, 17)):
            position = index if narrow else (6 * turn + index) % 8
            values[position] = roll(values[position] + roll(constant, turn + index), shift)
            keys.append(values[position])
        result.append([keys[i] for i in (0, 1, 2, 1, 3, 1)] if narrow else keys)
    return result


def block(key, block_bytes):
    words = struct.unpack("<4I", block_bytes)
    for row in key:
        pair_sums = [(words[i] ^ row[2*i]) + (words[i+1] ^ row[2*i+1]) for i in range(3)]
        words = (*[roll(value, shift) for value, shift in zip(pair_sums, (9, -5, -3))], words[0])
    return struct.pack("<4I", *words)


def encrypted_body(name, key_bytes, payload):
    salt = hashlib.sha256(b"XDZip owned EGG LEA fixture\0" + name).digest()[:key_bytes//2]
    derived = hashlib.pbkdf2_hmac("sha1", PASSWORD, salt, 1000, 2*key_bytes + 2)
    key = subkeys(derived[:key_bytes])
    ciphertext = bytearray()
    for offset in range(0, len(payload), 16):
        stream = block(key, (offset//16).to_bytes(16, "big"))
        ciphertext += bytes(a ^ b for a, b in zip(payload[offset:offset+16], stream))
    tag = hmac.digest(derived[key_bytes:2*key_bytes], ciphertext, "sha1")[:10]
    return salt + derived[-2:] + tag, ciphertext


def archive():
    deflated = zlib.compressobj(wbits=-15)
    deflate = deflated.compress(PLAIN) + deflated.flush()
    alone = lzma.compress(PLAIN, format=lzma.FORMAT_ALONE)
    methods = ((0, "store", PLAIN), (1, "deflate", deflate),
               (2, "bzip2", bz2.compress(PLAIN)), (4, "lzma", bytes(4) + alone[:5] + alone[13:]))
    data = bytearray(b"EGGA\0\1\1\0\0\0\0\0\0\0" + END)
    names = []
    for profile, size in ((5, 16), (6, 32)):
        for method, label, packed in methods:
            name = f"lea-{size * 8}-{label}.txt"
            raw_name = name.encode("ascii")
            encryption, ciphertext = encrypted_body(raw_name, size, packed)
            data += bytes.fromhex("e390850a") + struct.pack("<IQ", len(names), len(PLAIN))
            data += bytes.fromhex("ac91850a") + struct.pack("<BH", 0, len(raw_name)) + raw_name
            data += bytes.fromhex("0f47d108") + struct.pack("<BHB", 0, len(encryption)+1, profile) + encryption + END
            data += bytes.fromhex("130cb502") + struct.pack("<BBIII", method, 0, len(PLAIN),
                                                          len(ciphertext), zlib.crc32(PLAIN)) + END
            data += ciphertext
            names.append(name)
    return data + END, names


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--unegg", required=True, type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    candidate, names = archive()
    with tempfile.TemporaryDirectory(prefix="egg-lea-", dir=ROOT/"build/test-tmp") as temp:
        temp = Path(temp)
        fixture = temp/"lea.egg"
        fixture.write_bytes(candidate)
        output = temp/"out"
        output.mkdir()
        subprocess.run([args.unegg.resolve(), "-P", PASSWORD.decode(), "-d", output, fixture],
                       check=True, capture_output=True, timeout=60)
        for name in names:
            assert (output/name).read_bytes() == PLAIN, name
    fixture = ROOT/"tests/fixtures/egg/lea.egg"
    if args.check:
        assert fixture.read_bytes() == candidate
    else:
        fixture.write_bytes(candidate)
    print("Eight EGG LEA members verified against an independent extractor.")


if __name__ == "__main__":
    main()
