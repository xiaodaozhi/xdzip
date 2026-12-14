#!/usr/bin/env python3
"""Reproduce owned ARJ GOST vectors using the system libgcrypt (Linux or WSL)."""

import argparse
from contextlib import contextmanager
import ctypes as c
from pathlib import Path
import struct
import zlib

FIXTURES = Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "arj"
PASSWORD = b"fixture-password-for-arj-gost-with-second-half"
MODIFIER = -77
ALGORITHM = b"GOST28147"
S_BOX = b"1.2.643.2.2.30.0"
GCRYCTL_SET_SBOX = 73
MODE_ECB = 1
MODE_CFB = 2
LIB = c.CDLL("libgcrypt.so.20")
LIB.gcry_cipher_ctl.argtypes = [c.c_void_p, c.c_int, c.c_char_p, c.c_size_t]
LIB.gcry_cipher_setkey.argtypes = [c.c_void_p, c.c_char_p, c.c_size_t]
LIB.gcry_cipher_setiv.argtypes = LIB.gcry_cipher_setkey.argtypes
LIB.gcry_cipher_encrypt.argtypes = [c.c_void_p, c.c_void_p, c.c_size_t, c.c_char_p, c.c_size_t]


def check(result):
    if result:
        raise RuntimeError(f"libgcrypt error {result}")


@contextmanager
def cipher(mode, key, iv=None):
    handle = c.c_void_p()
    check(LIB.gcry_cipher_open(c.byref(handle), LIB.gcry_cipher_map_name(ALGORITHM), mode, 0))
    try:
        check(LIB.gcry_cipher_ctl(handle, GCRYCTL_SET_SBOX, S_BOX, len(S_BOX)))
        check(LIB.gcry_cipher_setkey(handle, key, len(key)))
        if iv is not None:
            check(LIB.gcry_cipher_setiv(handle, iv, len(iv)))

        def encrypt(data):
            result = c.create_string_buffer(len(data))
            check(LIB.gcry_cipher_encrypt(handle, result, len(result), data, len(data)))
            return result.raw

        yield encrypt
    finally:
        LIB.gcry_cipher_close(handle)


def encrypt_payload(version, seed, plain):
    if version == 4:
        master = bytes(
            sum(PASSWORD[i % len(PASSWORD)] * (2 ** (i % 7)) for i in range(j, 64, 5)) % 256
            for j in range(5)
        ).ljust(32, b"\0")
    else:
        master = PASSWORD[:32]
    seed_key = struct.pack("<8I", 3, 10, 6, 12, 5, 9, 0, 7)
    with cipher(MODE_ECB, seed_key) as encrypt:
        chain = encrypt(seed)

    key = master
    keys = [master]
    if version == 3:
        keys.append(PASSWORD[32:64].ljust(32, b"\0"))
    for segment in keys:
        with cipher(MODE_CFB, segment, chain) as encrypt:
            for _ in range(2048):
                key = encrypt(key)
        chain = key[-8:]

    with cipher(MODE_ECB, key) as encrypt:
        iv = encrypt(seed)
    with cipher(MODE_CFB, key, iv) as encrypt:
        return encrypt(plain)


def header(data, at):
    length, = struct.unpack_from("<H", data, at + 2)
    assert data[at : at + 2] == b"\x60\xea"
    end = at + 4 + length
    fields = bytearray(data[at + 4 : end])
    assert struct.unpack_from("<I", data, end)[0] == zlib.crc32(fields)
    assert data[end + 4 : end + 6] == b"\0\0"
    return fields, end + 6


def encode_header(fields):
    return (
        struct.pack("<HH", 0xEA60, len(fields))
        + fields
        + struct.pack("<IH", zlib.crc32(fields), 0)
    )


def build(version, method):
    data = (FIXTURES / f"m{method}-phrase.arj").read_bytes()
    main, member_at = header(data, 0)
    member, start = header(data, member_at)
    assert member[5] == method
    stop = start + struct.unpack_from("<I", member, 12)[0]
    assert data[stop:] == b"\x60\xea\0\0"
    main[4] |= 1
    main[28] = version
    member[4] |= 1
    member[7] = MODIFIER % 256
    if version == 3:
        # Unix stores the seed timestamp directly as seconds since the epoch.
        main[3] = member[3] = 2
        struct.pack_into("<I", member, 8, 1700000000)
        struct.pack_into("<H", member, 26, 0o100644)
    seed = bytes(member[8:12]) + struct.pack("<i", MODIFIER)
    payload = encrypt_payload(version, seed, data[start:stop])
    return encode_header(main) + encode_header(member) + payload + data[stop:]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify the committed bytes")
    args = parser.parse_args()
    LIB.gcry_check_version.restype = c.c_char_p
    print(f"libgcrypt {LIB.gcry_check_version(None).decode('ascii')}")
    for version, method in [(2, 0), (3, 1), (4, 4)]:
        path = FIXTURES / f"arj-gost-{version}.arj"
        expected = build(version, method)
        if args.check:
            if path.read_bytes() != expected:
                raise SystemExit(f"{path.name} differs")
        else:
            path.write_bytes(expected)
        print(f"{path.name} ({len(expected)} bytes)")


if __name__ == "__main__":
    main()
