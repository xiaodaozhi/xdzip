"""Generate the ALZ method 1 fixture, read back independently with unalz 0.2.1."""

import argparse
import bz2
from pathlib import Path
import struct
import zlib

def bits(data):
    return "".join(f"{byte:08b}" for byte in data)


def alz_block(data):
    stream = bits(bz2.compress(data))
    assert stream[32:80] == bits(bytes.fromhex("314159265359"))
    end = stream.rfind(bits(bytes.fromhex("177245385090")))
    assert 0 <= len(stream) - end - 80 < 8
    assert stream[112] == "0"
    return bits(b"DLZ\x01") + stream[113:end]


def zipcrypto(data, crc):
    def crc_byte(state, value):
        return zlib.crc32(bytes([value]), state ^ 0xffffffff) ^ 0xffffffff

    first, second, third = 0x12345678, 0x23456789, 0x34567890

    def update(value):
        nonlocal first, second, third
        first = crc_byte(first, value)
        second = ((second + (first & 255)) * 134775813 + 1) & 0xffffffff
        third = crc_byte(third, second >> 24)

    for value in b"fixture-password":
        update(value)
    ciphertext = bytearray()
    for value in bytes(range(11)) + bytes([crc >> 24]) + data:
        mask = (third | 2) & 0xffff
        ciphertext.append(value ^ ((mask * (mask ^ 1) >> 8) & 255))
        update(value)
    return ciphertext


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--split-dir", type=Path)
    args = parser.parse_args()
    first = bytes(range(256)) * 19
    second = b"ALZ modified BZip2 block\0" * 213
    body = first + second
    stream = alz_block(first) + alz_block(second) + bits(b"DLZ\x02")
    stream += "0" * (-len(stream) % 8)
    packed = int(stream, 2).to_bytes(len(stream) // 8, "big")
    crc = zlib.crc32(body)
    archive = bytearray(b"ALZ\x01\x01\x00\x01\x00")
    for name, encrypted in [(b"plain.bin", False), (b"encrypted.bin", True)]:
        archive += struct.pack(
            "<4sHBIBBBBIII", b"BLZ\x01", len(name), 0x20, 0x12345678,
            0x40 | encrypted, 0, 1, 0, crc, len(packed), len(body),
        )
        archive += name
        archive += zipcrypto(packed, crc) if encrypted else packed
    archive += b"CLZ\x02"
    args.output.write_bytes(archive)
    if args.split_dir:
        args.split_dir.mkdir(parents=True, exist_ok=True)
        header = archive[:8]
        tail = b"CLZ\x03" + bytes(12)
        first_cut, last_cut = 11, len(archive) - 52
        (args.split_dir / "split.alz").write_bytes(archive[:first_cut] + tail)
        (args.split_dir / "split.a00").write_bytes(header + archive[first_cut:last_cut] + tail)
        (args.split_dir / "split.a01").write_bytes(header + archive[last_cut:])


if __name__ == "__main__":
    main()
