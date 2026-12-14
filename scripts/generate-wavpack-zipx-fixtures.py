#!/usr/bin/env python3
"""Rebuild owned ZIPX method 97 fixtures with WavPack and WvUnpack 5.9.0."""
import argparse
from pathlib import Path
from runpy import run_path
import struct
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
ARCHIVE = run_path(str(ROOT / 'scripts/generate-zipx-fixtures.py'))['archive']


def chunk(tag, payload):
    return tag + struct.pack('<I', len(payload)) + payload + b'\0' * (len(payload) & 1)


def wave(channels, width, floating, frames, samples):
    alignment = channels * width
    rate = 44_100
    fmt = struct.pack('<HHIIHH', 3 if floating else 1, channels, rate,
                      rate * alignment, alignment, width * 8)
    fmt = chunk(b'fmt ', fmt + (b'\0\0' if floating else b''))
    fact = chunk(b'fact', struct.pack('<I', frames)) if floating else b''
    audio = b''.join(value.to_bytes(width, 'little') for value in samples)
    body = (b'WAVE' + fmt + fact + chunk(b'JUNK', b'owned-prefix')
            + chunk(b'data', audio) + chunk(b'JUNK', b'owned-tail'))
    return b'RIFF' + struct.pack('<I', len(body)) + body


def samples():
    yield 'mono8', wave(1, 1, False, 257, ((n * 1103) & 255 for n in range(257))), []
    values = (0, 0x80000000, 1, 0x00800000, 0x278d3537, 0x3f7db321, 0xbe8518fc,
              0x7f800000, 0xff800000, 0x7fc00044, 0xffc12345, 0x11a0b003)
    yield 'float', wave(2, 4, True, 384, (values[(n + n // 41) % len(values)]
                                          for n in range(768))), ['-x4']
    # The leading zero run and identical stereo exercise the optimized mono representation.
    data = (0 if n < 160 else ((n * (2**20 + 717)) ^ (n << 28)) & 0xffffffff
            for n in range(385))
    yield 'stereo32', wave(2, 4, False, 385, (v for n in data for v in (n, n))), ['-x4']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--wavpack', type=Path, required=True)
    parser.add_argument('--wvunpack', type=Path, required=True)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    scratch_root = ROOT / 'build/test-tmp'
    scratch_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='zipx-wavpack-', dir=scratch_root) as scratch:
        root = Path(scratch)
        for name, original, options in samples():
            wav = root / (name + '.wav')
            wv = wav.with_suffix('.wv')
            restored = root / (name + '-restored.wav')
            wav.write_bytes(original)
            subprocess.run([args.wavpack.resolve(), '-hh', '-m', '-q', '--blocksize=128',
                            *options, wav, '-o', wv], check=True, timeout=60)
            subprocess.run([args.wvunpack.resolve(), '-q', wv, '-o', restored],
                           check=True, timeout=60)
            assert original == restored.read_bytes(), name
            zipped = ARCHIVE([('original.wav', 97, 0, wv.read_bytes(), original)],
                             descriptor=name == 'float')
            fixture = ROOT / 'tests/fixtures/streams' / f'zipx-wavpack-{name}.zipx'
            if args.check:
                assert fixture.read_bytes() == zipped, name
            else:
                fixture.write_bytes(zipped)
            print(name, len(original), 'bytes independently verified')


if __name__ == '__main__':
    main()
