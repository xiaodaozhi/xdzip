"""Generate owned EGG solid streams with distinct file and CRC boundaries."""

import argparse
import bz2
from importlib import import_module
import lzma
from pathlib import Path
import struct
import zlib

mixed = import_module("generate-egg-multiblock-fixture")
END = mixed.END
NAMES = (b"folder/", b"folder/alpha.bin", b"empty.bin", b"omega.bin")
CONTENTS = (b"", b"Alpha solid data\n" * 97, b"", bytes(range(241)) * 7)


def frames(data):
    compressor = zlib.compressobj(wbits=-15)
    raw = compressor.compress(data) + compressor.flush()
    alone = lzma.compress(data, format=lzma.FORMAT_ALONE)
    cut = len(data) // 5
    return {
        "store": (0, data), "deflate": (1, raw), "bzip2": (2, bz2.compress(data)),
        "bzip2-members": (2, bz2.compress(data[:cut]) + bz2.compress(data[cut:])),
        "lzma": (4, bytes(4) + alone[:5] + alone[13:]),
    }


def archive(method, packed, contents):
    decoded = b"".join(contents)
    prefix = b"EGGA\0\1\1\0\0\0\0\0\0\0" + bytes.fromhex("60a0e524000000") + END
    data = bytearray(prefix)
    for index, (name, content) in enumerate(zip(NAMES, contents, strict=True)):
        data += bytes.fromhex("e390850a") + struct.pack("<IQ", index, len(content))
        data += bytes.fromhex("ac91850a") + struct.pack("<BH", 0, len(name)) + name
        data += bytes.fromhex("0b95862c000900") + bytes(8) + bytes([0x80 if name.endswith(b"/") else 0x20])
        data += END
    # Neither cut follows a file boundary. The concatenated packed bytes form
    # one codec stream and each independent output range has its own CRC.
    packed_cut = len(packed) // 2
    decoded_cut = len(decoded) // 3
    for payload, output in [(packed[:packed_cut], decoded[:decoded_cut]), (packed[packed_cut:], decoded[decoded_cut:])]:
        data += bytes.fromhex("130cb502") + struct.pack("<BBIII", method, 0, len(output), len(payload), zlib.crc32(output))
        data += END + payload
    return data + END


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--large", action="store_true")
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=True)
    for name, (method, packed) in frames(b"".join(CONTENTS)).items():
        (args.directory / f"{name}.egg").write_bytes(archive(method, packed, CONTENTS))
    azo_contents = (b"", mixed.FIFTH[:137], b"", mixed.FIFTH[137:])
    (args.directory / "azo.egg").write_bytes(archive(3, mixed.azo_frame(), azo_contents))
    if args.large:
        contents = (b"", b"A" * (16 * 1024 * 1024), b"", b"large selected member\n")
        compressor = zlib.compressobj(wbits=-15)
        packed = compressor.compress(b"".join(contents)) + compressor.flush()
        (args.directory / "large.egg").write_bytes(archive(1, packed, contents))


if __name__ == "__main__":
    main()
