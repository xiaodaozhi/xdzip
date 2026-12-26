#!/usr/bin/env python3
"""Synchronize Cargo from VERSION.json; --check never writes files."""
import argparse
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def version_info():
    return validate(json.loads((ROOT / 'VERSION.json').read_text()))

def validate(info):
    if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', info['version']):
        raise ValueError('Version must be major.minor.patch without leading zeros')
    if any(int(n) > 65535 for n in info['version'].split('.')):
        raise ValueError('Version components must fit Windows VERSIONINFO')
    channels = {'development': 'dev', 'alpha': 'alpha', 'beta': 'beta', 'rc': 'rc', 'stable': ''}
    if info['channel'] not in channels or type(info['build']) is not int or not 1 <= info['build'] <= 65535:
        raise ValueError('Invalid channel or build number')
    suffix = channels[info['channel']]
    number = info.get('prerelease_number', info['build'])
    if type(number) is not int or not 1 <= number <= 65535 or ('prerelease_number' in info and not suffix):
        raise ValueError('Invalid prerelease number')
    display = info['version'] + (f'-{suffix}.{number}' if suffix else '')
    return dict(info, display_version=display)

def next_version(version, part):
    index = ('major', 'minor', 'patch').index(part)
    numbers = list(map(int, version.split('.')))
    numbers[index] += 1
    numbers[index + 1:] = [0] * (2 - index)
    return '.'.join(map(str, numbers))

def bump(info, part):
    result = dict(info, version=next_version(info['version'], part), build=info['build'] + 1)
    result.pop('display_version', None)
    if 'prerelease_number' in result:
        result['prerelease_number'] = 1
    validate(result)
    return result

def set_version(source, section, value):
    pattern = r'(?ms)(^\[' + re.escape(section) + r'\]\n)(.*?)(?=^\[|\Z)'
    def update(match):
        body = match[2]
        if re.search(r'(?m)^version(?:\.workspace)?\s*=', body):
            body = re.sub(r'(?m)^version(?:\.workspace)?\s*=.*$', value, body, count=1)
        else:
            body = value + '\n' + body
        return match[1] + body
    result, count = re.subn(pattern, update, source, count=1)
    if count != 1:
        raise ValueError(f'Missing [{section}] section')
    return result

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--check', action='store_true')
    mode.add_argument('--bump', choices=('patch', 'minor', 'major'),
                      help='Advance the product version and build, then refresh the workspace lockfile')
    args = parser.parse_args()
    info = version_info()
    updates = {}
    if args.bump:
        next_version = bump(info, args.bump)
        updates[ROOT / 'VERSION.json'] = json.dumps(next_version, separators=(',', ':')) + '\n'
        info = validate(next_version)
    root = ROOT / 'Cargo.toml'
    updates[root] = set_version(root.read_text(), 'workspace.package', f'version = "{info["display_version"]}"')
    for path in list((ROOT / 'crates').glob('*/Cargo.toml')) + list((ROOT / 'tools').glob('*/Cargo.toml')):
        updates[path] = set_version(path.read_text(), 'package', 'version.workspace = true')
    for path, expected in updates.items():
        if args.check:
            if not path.exists() or path.read_text() != expected:
                raise SystemExit(f'Stale version metadata: {path.relative_to(ROOT)}')
        elif not path.exists() or path.read_text() != expected:
            path.write_text(expected, newline='\n')
    if args.bump:
        # Restrict resolution to workspace members. Keep the edited files for
        # inspection on failure so a retry only needs the Cargo command.
        subprocess.run(['cargo', 'update', '--workspace', '--offline'], cwd=ROOT, check=True)
    print('Product and Cargo versions match:', info['display_version'])

if __name__ == '__main__':
    main()
