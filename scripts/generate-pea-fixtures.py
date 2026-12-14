"""Generate deterministic PEA test inputs using the official Windows reference."""
import argparse
from pathlib import Path
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "tests/fixtures/pea"
CONTENTS = {
    "many.bin": b"A" * (1024 * 1024) + bytes(range(251)),
    "short.txt": b"PEA block fixture\n" * 40,
    "empty.txt": b"",
}


def stable_names(data):
    """Remove the generator's physical directory and timestamps from the fixture."""
    assert data[:5] == bytes.fromhex("ea01060000") and data[16] in (1, 2, 3)
    buffer = struct.unpack_from("<I", data, 20)[0]
    at = 24
    output = bytearray(data[:at])
    while True:
        length = struct.unpack_from("<H", data, at)[0]
        if not length:
            assert data[at:] == b"\0\0EOA\0"
            return output + data[at:]
        at += 2
        basename = data[at:at + length].split(b"\\")[-1]
        assert basename.decode("ascii") in CONTENTS
        at += length + 8
        size = struct.unpack_from("<Q", data, at)[0]
        start = at
        at += 8
        if size:
            for _ in range(0, size, buffer):
                count = struct.unpack_from("<I", data, at)[0]
                at += count + 4
            at += 4
        name = b"C:\\XDZipFixture\\inputs\\" + basename
        output += struct.pack("<H", len(name)) + name + bytes(8) + data[start:at]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pea", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    tool = args.pea.resolve()
    with tempfile.TemporaryDirectory(dir=ROOT/"build/test-tmp", prefix="pea-reference-") as directory:
        work = Path(directory)
        for name, data in CONTENTS.items():
            (work/name).write_bytes(data)
        for method in (1, 2, 3):
            original = work/f"native-{method}"
            fixture = work/f"pcompress{method}.pea"
            subprocess.run([tool, "PEA", original, "0", f"PCOMPRESS{method}", "NOALGO",
                            "NOALGO", "NOALGO", "HIDDEN", "FROMCL", *(work/n for n in CONTENTS)],
                           cwd=work, timeout=45, check=True, creationflags=subprocess.CREATE_NO_WINDOW)
            data = stable_names(original.with_suffix(".pea").read_bytes())
            fixture.write_bytes(data)
            unpacked = work/f"unpacked-{method}"
            subprocess.run([tool, "UNPEA", fixture, unpacked, "RESETDATE", "RESETATTR",
                            "EXTRACT2DIR", "HIDDEN"], cwd=work, timeout=45, check=True,
                           creationflags=subprocess.CREATE_NO_WINDOW)
            assert {p.name: p.read_bytes() for p in unpacked.rglob("*") if p.is_file()} == CONTENTS
            target = OUTPUT / fixture.name
            if args.check:
                assert target.read_bytes() == data, fixture.name
            else:
                OUTPUT.mkdir(exist_ok=True)
                target.write_bytes(data)
    print("PEA PCOMPRESS1–3 fixtures checked against the official extractor.")


if __name__ == "__main__":
    main()
