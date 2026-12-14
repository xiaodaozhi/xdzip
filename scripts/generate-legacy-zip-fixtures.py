#!/usr/bin/env python3
"""Generate deterministic, project-owned inputs for historic ZIP methods."""
import argparse
from pathlib import Path
import subprocess
import tempfile

from importlib.util import module_from_spec, spec_from_file_location

ROOT = Path(__file__).resolve().parents[1]
SAMPLES = ROOT / "tests" / "fixtures" / "streams"
SPEC = spec_from_file_location("zip_fixtures", Path(__file__).with_name("generate-zipx-fixtures.py"))
ZIP = module_from_spec(SPEC)
SPEC.loader.exec_module(ZIP)


class Bits:
    def __init__(self):
        self.pending = 0
        self.count = 0
        self.data = bytearray()

    def append(self, value, width):
        assert 0 <= value < 1 << width
        self.pending |= value << self.count
        self.count += width
        while self.count >= 8:
            self.data.append(self.pending & 255)
            self.count -= 8
            self.pending >>= 8

    def finish(self):
        if self.count:
            self.append(0, 8 - self.count)
        return bytes(self.data)


def shrink():
    bits = Bits()
    for code in [65, 257, 66, 256, 2, 257, 256, 1]:
        bits.append(code, 9)
    for code in [258, 256, 2, 88]:
        bits.append(code, 10)
    return bits.finish(), b"AAABAABAX"


def reduce(factor):
    bits = Bits()
    for previous in reversed(range(256)):
        bits.append(int(previous == 65), 6)
        if previous == 65:
            bits.append(66, 8)
    bits.append(65, 8)
    bits.append(0, 2)  # follower bit, then the index in the singleton set
    length_mask = 255 >> factor
    for value in (144, length_mask, 4, 1, 144, 0):
        bits.append(value, 8)
    length = length_mask + 7
    return bits.finish(), (b"AB" * ((length + 3) // 2))[:length + 2] + b"\x90"


def implode(coded_literals, large_window):
    bits = Bits()
    if coded_literals:
        bits.append(15, 8)
        for _ in range(16):
            bits.append(0xf7, 8)
    for _ in range(2):
        bits.append(3, 8)
        for _ in range(4):
            bits.append(0xf5, 8)
    for value in b"AB":
        bits.append(1, 1)
        if coded_literals:
            complement = (value ^ 0xff)
            bits.append(int(f"{complement:08b}"[::-1], 2), 8)
        else:
            bits.append(value, 8)
    bits.append(0, 1)
    bits.append(1, 7 if large_window else 6)
    bits.append(63, 6)  # complemented canonical symbol zero, upper distance
    bits.append(0, 6)   # complemented canonical symbol 63, extended length
    bits.append(11, 8)
    length = 78 + int(coded_literals)
    return bits.finish(), (b"AB" * ((length + 1) // 2))[:length]


def samples():
    packed, original = shrink()
    yield "shrink", 1, 0, packed, original
    for factor in range(1, 5):
        packed, original = reduce(factor)
        yield f"reduce-{factor}", factor + 1, 0, packed, original
    for flag in range(4):
        packed, original = implode(bool(flag & 2), bool(flag & 1))
        yield f"implode-{flag}", 6, flag << 1, packed, original
    # Published plain-literal DCL wire vector from the zlib blast reference.
    yield "dcl", 10, 0, bytes.fromhex("00 04 82 24 25 8f 80 7f"), b"AIAIAIAIAIAIA"
    bits = Bits()
    bits.append(1, 8)  # coded literals
    bits.append(6, 8)
    for _ in range(3):
        bits.append(0, 1)
        bits.append(49, 6)  # A
        bits.append(0, 1)
        bits.append(84, 7)  # B
    bits.append(1, 1)
    bits.append(0, 7)  # length code 15
    bits.append(255, 8)
    yield "dcl-coded", 10, 0, bits.finish(), b"ABABAB"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seven-zip", type=Path, required=True)
    parser.add_argument("--reduce-python", type=Path, required=True,
                        help="Python executable used by the Binary Refinery reference")
    parser.add_argument("--reduce-library", type=Path, required=True,
                        help="path to the refinery package in the pinned reference source tree")
    parser.add_argument("--dcl-reference", type=Path, required=True,
                        help="zlib contrib/blast test executable")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    seven = args.seven_zip.resolve()
    reduce_python = args.reduce_python.resolve()
    with tempfile.TemporaryDirectory(prefix="zip-legacy-", dir=ROOT / "build" / "test-tmp") as temp:
        temp = Path(temp)
        for label, method, flags, packed, original in samples():
            name = f"zip-legacy-{label}.zip"
            path = temp / name
            data = ZIP.archive([("hello.txt", method, flags, packed, original)])
            path.write_bytes(data)
            if 2 <= method <= 5:
                raw = temp / "reduce.dat"
                raw.write_bytes(packed)
                code = ("from pathlib import Path; import sys, types; "
                        "package = types.ModuleType('refinery'); package.__path__ = [sys.argv[4]]; "
                        "sys.modules['refinery'] = package; "
                        "from refinery.lib.zip.legacy import unreduce; "
                        "sys.stdout.buffer.write(unreduce(Path(sys.argv[1]).read_bytes(), int(sys.argv[2]), int(sys.argv[3])))")
                decoded = subprocess.check_output(
                    [str(reduce_python), "-c", code, str(raw), str(len(original)),
                     str(method - 1), str(args.reduce_library.resolve())], timeout=60
                )
            elif method == 10:
                decoded = subprocess.check_output([str(args.dcl_reference.resolve())], input=packed, timeout=60)
            else:
                decoded = subprocess.check_output([str(seven), "x", "-so", "-bd", str(path)], timeout=60)
            assert decoded == original, (label, decoded, original)
            output = SAMPLES / name
            if args.check:
                assert output.read_bytes() == data, name
            else:
                output.write_bytes(data)
    print("Historic ZIP fixtures verified against independent decoders.")


if __name__ == "__main__":
    main()
