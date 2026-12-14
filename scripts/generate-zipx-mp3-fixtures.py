#!/usr/bin/env python3
"""Generate independently encoded, project-owned ZIPX method 94 fixtures."""

import argparse
from array import array
import ctypes as c
from math import pi, sin
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib


def audio(directory, lib):
    lame = c.CDLL(str(lib))
    lame.lame_init.restype = c.c_void_p
    for method in ("lame_set_in_samplerate", "lame_set_out_samplerate", "lame_set_num_channels", "lame_set_brate", "lame_set_VBR", "lame_set_bWriteVbrTag", "lame_set_error_protection"):
        getattr(lame, method).argtypes = (c.c_void_p, c.c_int)
    lame.lame_init_params.argtypes = (c.c_void_p,)
    lame.lame_encode_buffer.argtypes = (c.c_void_p, c.c_void_p, c.c_void_p, c.c_int, c.c_void_p, c.c_int)
    lame.lame_encode_flush.argtypes = (c.c_void_p, c.c_void_p, c.c_int)
    lame.lame_close.argtypes = (c.c_void_p,)
    for name, channels, rate, vbr, tag, protection in [
        ("art-mono", 1, 48000, False, False, False),
        ("art-stereo", 2, 44100, False, False, False),
        ("art-vbr", 2, 44100, True, True, False),
        ("art-crc", 1, 32000, False, False, True),
    ]:
        params = lame.lame_init()
        assert params
        assert lame.lame_set_in_samplerate(params, rate) == 0
        assert lame.lame_set_out_samplerate(params, rate) == 0
        assert lame.lame_set_num_channels(params, channels) == 0
        assert lame.lame_set_brate(params, 128) == 0
        assert lame.lame_set_error_protection(params, protection) == 0
        if vbr:
            assert lame.lame_set_VBR(params, 4) == 0
        assert lame.lame_set_bWriteVbrTag(params, 0) == 0
        assert lame.lame_init_params(params) == 0
        count = rate * 2
        tracks = []
        for pitches in [(230, 335), (440, 649)]:
            samples = array("h")
            for i in range(count):
                t = i / rate
                channel = sum(sin(2 * pi * frequency * t) for frequency in pitches)
                ramp = (i % (rate // 8)) / (rate // 8)
                samples.append(int(9000 * channel * ramp))
            tracks.append((c.c_short * count).from_buffer_copy(samples.tobytes()))
        result = c.create_string_buffer(3 * count + 7200)
        length = lame.lame_encode_buffer(params, *tracks, count, result, len(result))
        assert length >= 0
        tail = lame.lame_encode_flush(params, c.byref(result, length), len(result) - length)
        assert tail >= 0
        lame.lame_close(params)
        prefix = b"ID3\x04\x00\x00\0\0\0\0" if tag else b""
        suffix = b"TAG" + bytes(125) if tag else b""
        (directory / f"{name}.mp3").write_bytes(prefix + result.raw[:length + tail] + suffix)


def archives(directory):
    for packed in directory.glob("*.pmp"):
        raw = packed.with_suffix(".mp3").read_bytes()
        compressed = packed.read_bytes()
        crc = zlib.crc32(raw)
        name = packed.with_suffix(".mp3").name.encode()
        local = struct.pack("<4s5H3I2H", b"PK\x03\x04", 20, 0, 94, 0, 0x5821, crc, len(compressed), len(raw), len(name), 0)
        central = struct.pack("<4s6H3I5H2I", b"PK\x01\x02", 20, 20, 0, 94, 0, 0x5821, crc, len(compressed), len(raw), len(name), 0, 0, 0, 0, 0, 0)
        eocd = struct.pack("<4s4H2IH", b"PK\x05\x06", 0, 0, 1, 1, len(central) + len(name), len(local) + len(name) + len(compressed), 0)
        role = packed.stem.removeprefix("art-")
        yield f"zipx-mp3-{role}.zipx", local + name + compressed + central + name + eocd


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lame", type=Path, required=True, help="LAME 3.100 library")
    parser.add_argument("--packmp3", type=Path, required=True, help="PackMP3 1.0g executable")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    build = root / "build"
    build.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="mp3-fixtures-", dir=build) as folder:
        directory = Path(folder)
        audio(directory, args.lame.resolve())
        (directory / "silence.mp3").write_bytes((bytes.fromhex("fffb90c4") + bytes(413)) * 135)
        sources = sorted(path.name for path in directory.glob("*.mp3"))
        tool = str(args.packmp3.resolve())
        subprocess.run([tool, *sources], cwd=directory, input=b"\n", check=True, timeout=60)
        for source in sources:
            path = directory / source
            expected = path.read_bytes()
            path.unlink()
            subprocess.run([tool, path.with_suffix(".pmp").name], cwd=directory, input=b"\n",
                           check=True, timeout=60, stdout=subprocess.DEVNULL)
            if path.read_bytes() != expected:
                raise SystemExit(f"PackMP3 round trip differs for {source}")
        for name, data in sorted(archives(directory)):
            output = root / "tests" / "fixtures" / "streams" / name
            if args.check:
                if output.read_bytes() != data:
                    raise SystemExit(f"{name} differs from the committed fixture")
            else:
                output.write_bytes(data)
            print(f"{name} ({len(data)} bytes)")
