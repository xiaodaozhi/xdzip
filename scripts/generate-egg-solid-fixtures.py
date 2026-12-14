"""Generate owned EGG solid streams with distinct file and CRC boundaries."""

import argparse
import bz2
from importlib import import_module
import lzma
from pathlib import Path
import struct
import subprocess
import tempfile
import zipfile
import zlib

mixed = import_module("generate-egg-multiblock-fixture")
lea = import_module("generate-egg-lea-fixture")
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


def encrypt(algorithm, name, packed, seven_zip):
    if algorithm.startswith("lea"):
        profile = 5 if algorithm == "lea128" else 6
        material, sealed = lea.encrypted_body(name, 16 if profile == 5 else 32, packed)
    else:
        profile = {"zipcrypto": 0, "aes128": 1, "aes256": 2}[algorithm]
        option = {"zipcrypto": "ZipCrypto", "aes128": "AES128", "aes256": "AES256"}[algorithm]
        with tempfile.TemporaryDirectory(prefix="xdzip-egg-cipher-") as folder:
            temp = Path(folder)
            (temp / "block.bin").write_bytes(packed)
            subprocess.run([seven_zip, "a", "-tzip", "-mx=0", f"-mem={option}",
                            "-pfixture-password", "block.zip", "block.bin"],
                           cwd=temp, check=True, capture_output=True, timeout=30)
            archive = temp / "block.zip"
            with zipfile.ZipFile(archive) as reference:
                entry = reference.getinfo("block.bin")
            data = archive.read_bytes()
        local = entry.header_offset
        name_len, extra_len = struct.unpack_from("<HH", data, local + 26)
        position = local + 30 + name_len + extra_len
        payload = data[position:position + entry.compress_size]
        if profile == 0:
            verifier = (struct.unpack_from("<H", data, local + 10)[0] >> 8
                        if entry.flag_bits & 8 else entry.CRC >> 24)
            material = payload[:12] + struct.pack("<I", (entry.CRC & 0xffffff) | verifier << 24)
            sealed = payload[12:]
        else:
            salt_and_verifier = 10 if profile == 1 else 18
            material = payload[:salt_and_verifier] + payload[-10:]
            sealed = payload[salt_and_verifier:-10]
        assert len(sealed) == len(packed)
    header = (bytes.fromhex("0f47d108") + struct.pack("<BHB", 0, len(material) + 1, profile)
              + material)
    return header, sealed


def archive(method, packed, contents, *, profiles=None, seven_zip=None):
    decoded = b"".join(contents)
    prefix = b"EGGA\0\1\1\0\0\0\0\0\0\0" + bytes.fromhex("60a0e524000000") + END
    data = bytearray(prefix)
    # Neither cut follows a file boundary. The concatenated packed bytes form
    # one codec stream and each independent output range has its own CRC.
    packed_cut = len(packed) // 2
    decoded_cut = len(decoded) // 3
    blocks = [(packed[:packed_cut], decoded[:decoded_cut]), (packed[packed_cut:], decoded[decoded_cut:])]
    groups = {1: blocks[:1], 3: blocks[1:]} if profiles and 1 in profiles else {3: blocks}
    for index, (name, content) in enumerate(zip(NAMES, contents, strict=True)):
        data += bytes.fromhex("e390850a") + struct.pack("<IQ", index, len(content))
        data += bytes.fromhex("ac91850a") + struct.pack("<BH", 0, len(name)) + name
        data += bytes.fromhex("0b95862c000900") + bytes(8) + bytes([0x80 if name.endswith(b"/") else 0x20])
        group = groups.get(index, ())
        payload = b"".join(block for block, _ in group)
        if profiles and index in profiles:
            header, payload = encrypt(profiles[index], name, payload, seven_zip)
            data += header
        data += END
        offset = 0
        for fragment, output in group:
            size = len(fragment)
            data += bytes.fromhex("130cb502") + struct.pack("<BBIII", method, 0, len(output), size, zlib.crc32(output))
            data += END + payload[offset:offset+size]
            offset += size
    return data + END


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--large", action="store_true")
    parser.add_argument("--seven-zip", type=Path)
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=True)
    compressed = frames(b"".join(CONTENTS))
    for name, (method, packed) in compressed.items():
        (args.directory / f"{name}.egg").write_bytes(archive(method, packed, CONTENTS))
    azo_contents = (b"", mixed.FIFTH[:137], b"", mixed.FIFTH[137:])
    (args.directory / "azo.egg").write_bytes(archive(3, mixed.azo_frame(), azo_contents))
    if args.seven_zip:
        seven_zip = args.seven_zip.resolve()
        for name in ("zipcrypto", "aes128", "aes256", "lea128", "lea256", "mixed"):
            profiles = {1: "aes128", 3: "lea256"} if name == "mixed" else {3: name}
            encrypted = archive(*compressed["deflate"], CONTENTS, profiles=profiles, seven_zip=seven_zip)
            (args.directory / f"encrypted-{name}.egg").write_bytes(encrypted)
    if args.large:
        contents = (b"", b"A" * (16 * 1024 * 1024), b"", b"large selected member\n")
        compressor = zlib.compressobj(wbits=-15)
        packed = compressor.compress(b"".join(contents)) + compressor.flush()
        (args.directory / "large.egg").write_bytes(archive(1, packed, contents))


if __name__ == "__main__":
    main()
