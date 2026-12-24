"""Build a small archive tree for real desktop navigation and extraction tests."""
import argparse
from io import BytesIO
from pathlib import Path
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def package(entries):
    data = BytesIO()
    with zipfile.ZipFile(data, 'w') as archive:
        for name, content in entries:
            archive.writestr(zipfile.ZipInfo(name), content)
    return data.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    output = parser.parse_args().output.resolve()
    if not output.is_relative_to(ROOT / 'build') or output.name != 'nested.zip':
        parser.error('Expected nested.zip under build/')
    leaf = package([('note.txt', b'inner bytes'), ('nested.zip', b'cannot overwrite parent')]
                   + [(f'page-{i}.txt', b'') for i in range(140)])
    middle = BytesIO()
    with tarfile.open(fileobj=middle, mode='w') as archive:
        entry = tarfile.TarInfo('docs/inside.ZIP')
        entry.size = len(leaf)
        archive.addfile(entry, BytesIO(leaf))
    deep = leaf
    for _ in range(8):
        deep = package([('deeper.zip', deep)])
    encrypted = (ROOT / 'tests/fixtures/aescrypt/v2-phrase.aes').read_bytes()
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(package([('folder/middle.tar', middle.getvalue()),
                                ('broken.zip', b'invalid archive'),
                                ('private.aes', encrypted), ('deep.zip', deep)]))


if __name__ == '__main__':
    main()
