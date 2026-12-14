"""Generate a non-solid EGG fixture with plain and encrypted multi-block files."""

import argparse
import bz2
from importlib import import_module
import lzma
from pathlib import Path
import struct
import zlib

lea = import_module("generate-egg-lea-fixture")
END = lea.END
FIRST = bytes(range(251))
SECOND = b"raw deflate block\0" * 37
THIRD = b"BZip2 block\r\n" * 51
FOURTH = b"LZMA block\xff" * 72
AZO_FILTERED = b"AB\xe8\x19\0\0\0tail"
FIFTH = b"AB\xe8\x17\0\0\0tail" + b"Q" * 576


def azo_frame():
    # AZO Appendix A. A literal Q followed by distance 1 from the recent list
    # and length code 80 plus six extra bits (37), for a 575-byte match.
    # Arithmetic termination is zero-padded only to the next whole byte.
    entropy = bytes.fromhex("51aa12a0")
    blocks = [(len(AZO_FILTERED), AZO_FILTERED), (576, entropy)]
    return b"1\x01" + b"".join(
        struct.pack(">III", size, len(packed), size ^ len(packed)) + packed
        for size, packed in blocks
    ) + bytes(12)


def archive():
    deflate = zlib.compressobj(wbits=-15)
    alone = lzma.compress(FOURTH, format=lzma.FORMAT_ALONE)
    blocks = [(0, FIRST, FIRST), (1, SECOND, deflate.compress(SECOND) + deflate.flush()),
              (2, THIRD, bz2.compress(THIRD)), (4, FOURTH, bytes(4) + alone[:5] + alone[13:]),
              (3, FIFTH, azo_frame())]
    data = bytearray(b"EGGA\0\1\1\0\0\0\0\0\0\0" + END)
    for number, name, profile in [(0, b"plain.bin", 0), (1, b"encrypted.bin", 6)]:
        packed = b"".join(packed for _, _, packed in blocks)
        data += bytes.fromhex("e390850a") + struct.pack("<IQ", number, sum(len(p) for _, p, _ in blocks))
        data += bytes.fromhex("ac91850a") + struct.pack("<BH", 0, len(name)) + name
        if profile:
            encryption, packed = lea.encrypted_body(name, 32, packed)
            data += bytes.fromhex("0f47d108") + struct.pack("<BHB", 0, len(encryption)+1, profile)
            data += encryption
        data += END
        offset = 0
        for method, plain, payload in blocks:
            size = len(payload)
            data += bytes.fromhex("130cb502") + struct.pack("<BBIII", method, 0, len(plain), size, zlib.crc32(plain))
            data += END + packed[offset:offset+size]
            offset += size
    return data + END


def split_archive(data, directory):
    block = bytes.fromhex("130cb502")
    positions = [pos for pos in range(len(data)) if data.startswith(block, pos)]
    assert len(positions) == 10
    first_end = positions[4] + 22 + 4  # Plain AZO payload.
    second_end = positions[8] + 22 + 6  # Encrypted payload.
    pieces = [data[18:first_end], data[first_end:second_end], data[second_end:]]
    ids = [0, 0x4201DD03, 0x903AB22B, 0xC602E141, 0]
    directory.mkdir(parents=True, exist_ok=True)
    for index, piece in enumerate(pieces, 1):
        prefix = (data[:6] + struct.pack("<I", ids[index]) + bytes(4)
                  + bytes.fromhex("62a2f524000800")
                  + struct.pack("<II", ids[index - 1], ids[index + 1]) + END)
        (directory / f"owned.vol{index}.egg").write_bytes(prefix + piece)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--split-dir", type=Path)
    args = parser.parse_args()
    data = archive()
    args.output.write_bytes(data)
    if args.split_dir is not None:
        split_archive(data, args.split_dir)


if __name__ == "__main__":
    main()
