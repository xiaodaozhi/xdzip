"""Generate EGG entries with mixed declared filename encodings and a forward parent ID."""

import argparse
from io import BytesIO
from pathlib import Path
import struct
import zlib

END = bytes.fromhex("2282e208")


def archive():
    output = BytesIO()
    output.write(b"EGGA\0\1\1\0\0\0\0\0\0\0" + END)
    for file_id, name, codepage, parent, payload in [
        (12, "表.txt".encode("cp932"), 932, 77, b"Shift-JIS\n"),
        (34, "뷁.txt".encode("cp949"), 949, None, b"CP949\n"),
        (56, "中文.txt".encode(), None, None, b"UTF-8\n"),
        (77, b"folder", None, None, None),
    ]:
        output.write(bytes.fromhex("e390850a") + struct.pack("<IQ", file_id, len(payload or b"")))
        flags = 0
        name_field = bytearray()
        if codepage is not None:
            flags |= 8
            name_field += struct.pack("<H", codepage)
        if parent is not None:
            flags |= 16
            name_field += struct.pack("<I", parent)
        name_field += name
        output.write(bytes.fromhex("ac91850a") + struct.pack("<BH", flags, len(name_field)) + name_field)
        if payload is None:
            output.write(bytes.fromhex("0b95862c") + struct.pack("<BHQB", 0, 9, 0, 0x80))
        output.write(END)
        if payload is not None:
            output.write(bytes.fromhex("130cb502") +
                         struct.pack("<BBIII", 0, 0, len(payload), len(payload), zlib.crc32(payload)))
            output.write(END + payload)
    output.write(END)
    return output.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.parse_args().output.write_bytes(archive())
