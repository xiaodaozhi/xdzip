"""Read the architecture of a Windows executable or DLL from its PE header."""

import struct
from pathlib import Path


def pe_architecture(path):
    with Path(path).open('rb') as stream:
        header = stream.read(64)
        if len(header) != 64 or header[:2] != b'MZ':
            raise ValueError('Missing DOS header: ' + Path(path).name)
        offset = struct.unpack_from('<I', header, 60)[0]
        if not 64 <= offset <= 1024 * 1024:
            raise ValueError('Invalid PE header offset: ' + Path(path).name)
        stream.seek(offset)
        pe = stream.read(6)
    if len(pe) != 6 or pe[:4] != b'PE\0\0':
        raise ValueError('Missing PE header: ' + Path(path).name)
    try:
        return {0x014c: 'x86', 0x8664: 'x86_64', 0xaa64: 'arm64'}[struct.unpack_from('<H', pe, 4)[0]]
    except KeyError:
        raise ValueError('Unsupported PE machine: ' + Path(path).name) from None


def runtime_config_path(root, architecture):
    return Path(root)/'scripts'/('windows-runtime-x86.json' if architecture == 'x86' else 'windows-runtime.json')
