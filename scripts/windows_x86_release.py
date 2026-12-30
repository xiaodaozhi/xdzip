"""Bind the verified Windows x86 assets to the Release run and frozen source."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

from release_handoff import inventory


def context():
    return {
        'schema_version': 1,
        'repository': os.environ['GITHUB_REPOSITORY'],
        'run_id': os.environ['GITHUB_RUN_ID'],
        'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
        'version': json.loads(Path('VERSION.json').read_bytes()),
    }


def assets(record):
    version = record['version']
    display = version['version']
    if version['channel'] != 'stable':
        channel = 'dev' if version['channel'] == 'development' else version['channel']
        display += f"-{channel}.{version.get('prerelease_number', version['build'])}"
    return {f'xdzip-{display}-windows-x86-setup.exe', f'xdzip-{display}-windows-x86.zip',
            f'xdzip-cli-{display}-windows-x86.zip', f'xdzip-{display}-windows-x86-materials.tar.gz'}


def seal(directory):
    record = context()
    files = inventory(directory)
    if files.keys() != assets(record):
        raise ValueError('Unexpected Windows x86 release inventory')
    record['verified'] = files
    review = Path('build/review')
    for name in ('verify.json', 'x86-install.json', 'x86-update/result.json', 'x86-native-sessions.json'):
        if json.loads((review/name).read_bytes()).get('status') != 'passed':
            raise ValueError('Missing successful Windows x86 acceptance: '+name)
    install = json.loads((review/'x86-install.json').read_bytes())
    setup = next(name for name in files if name.endswith('-setup.exe'))
    if install.get('architecture') != 'x86' or install.get('package_sha256') != files[setup]:
        raise ValueError('Windows x86 installer acceptance does not cover the staged installer')
    (directory/'receipt.json').write_text(json.dumps(record, indent=2)+'\n', encoding='utf-8')


def collect(directory):
    record = context()
    files = inventory(directory)
    receipt = json.loads((directory/'receipt.json').read_bytes())
    if files.keys() != assets(record) or receipt != {**record, 'verified': files}:
        raise ValueError('Windows x86 release receipt or asset checksum mismatch')
    for name in files:
        target = Path('build/packages')/name
        with target.open('xb') as output, (directory/name).open('rb') as source:
            shutil.copyfileobj(source, output)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['seal', 'collect'])
    args = parser.parse_args()
    if args.action == 'seal':
        seal(Path('build/staged-x86'))
    else:
        collect(Path('build/downloaded/release-verified-Windows-X86'))
