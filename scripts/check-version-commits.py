#!/usr/bin/env python3
"""Check each incoming commit against its parents, including the PR test merge."""
import argparse
from functools import cache
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import subprocess
import tomllib

validate = runpy.run_path(str(Path(__file__).with_name('sync-version.py')))['validate']
CHANNELS = ('development', 'alpha', 'beta', 'rc', 'stable')
CARGO_FILES = {'Cargo.toml', 'Cargo.lock'}


def product_input(path):
    item = PurePosixPath(path)
    if ('tests' in item.parts or item.name == 'tests.rs'
            or path.endswith(('_tests.rs', '_test.rs', '.md'))):
        return False
    return path.startswith(('apps/desktop/', 'crates/', 'tools/native-codec/', 'tools/image-preview/',
                            'resources/i18n/', 'third_party/', 'patches/')) or path in {
        'CMakeLists.txt', 'resources/ui-languages.json',
        'resources/update-trust.json', 'resources/sparkle-update-key.json',
    }


def desktop_test_timeout_only(parent, commit):
    diff = git('diff', '--unified=0', '--no-ext-diff', '--no-textconv', parent, commit,
               '--', 'apps/desktop/CMakeLists.txt')
    _, _, hunks = diff.partition('\n@@')
    changed = [line[1:].strip() for line in hunks.splitlines() if line.startswith(('+', '-'))]
    timeout = re.compile(r'set_tests_properties\(qt_zip_browser PROPERTIES TIMEOUT [1-9][0-9]*\)')
    return (all(line.startswith('#') or timeout.fullmatch(line) for line in changed)
            and any(timeout.fullmatch(line) for line in changed))


def order(info):
    return (tuple(map(int, info['version'].split('.'))), CHANNELS.index(info['channel']),
            info.get('prerelease_number', info['build']) if info['channel'] != 'stable' else 0)


def git(*args):
    return subprocess.check_output(['git', *args]).decode('utf-8')


@cache
def version(commit):
    return validate(json.loads(git('show', f'{commit}:VERSION.json')))


def check_cargo(commit, expected):
    manifest = tomllib.loads(git('show', f'{commit}:Cargo.toml'))
    lock = tomllib.loads(git('show', f'{commit}:Cargo.lock'))
    local = [p for p in lock['package'] if 'source' not in p and p['name'].startswith('xdzip-')]
    if (manifest['workspace']['package']['version'] != expected or not local
            or any(p['version'] != expected for p in local)):
        raise ValueError(f'synchronize Cargo.toml and Cargo.lock with {expected} in this commit')


def check_commit(commit, parents):
    current = version(commit)
    previous = [version(p) for p in parents]
    paths = set()
    if len(parents) == 1:
        paths = set(git('diff', '--no-renames', '--name-only', '-z', parents[0], commit).split('\0'))
        product_paths = {path for path in paths if product_input(path)}
        if ('apps/desktop/CMakeLists.txt' in product_paths
                and desktop_test_timeout_only(parents[0], commit)):
            product_paths.remove('apps/desktop/CMakeLists.txt')
        required = bool(product_paths)
        # Cargo also changes during a metadata-only channel promotion.
        if current == previous[0] and paths & CARGO_FILES:
            required = True
        if required and current == previous[0]:
            reason = git('show', '-s', '--format=%(trailers:key=No-Product-Change,valueonly)', commit)
            if reason.strip():
                required = False
                print(f'{commit[:12]} review No-Product-Change in commit message')
    elif len(parents) == 2:
        # Identical edits on parallel branches merge cleanly but reuse the same identity.
        base = version(git('merge-base', *parents).strip())
        required = all(parent != base for parent in previous)
    else:
        raise ValueError('expected a normal commit or a two-parent merge')

    if required and any(current['version'] == parent['version'] for parent in previous):
        raise ValueError('bump major.minor.patch and build in the functional commit')
    for parent in previous:
        if current != parent or required:
            if order(current) <= order(parent) or current['build'] <= parent['build']:
                raise ValueError('advance both product version and build beyond '
                                 f'{parent["display_version"]} build {parent["build"]} in this commit')
    if current != previous[0] or len(parents) == 2 or paths & CARGO_FILES:
        check_cargo(commit, current['display_version'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('base', help='exclusive base revision, usually origin/main or the pre-push SHA')
    args = parser.parse_args()
    commits = git('rev-list', '--reverse', '--parents', f'{args.base}..HEAD').splitlines()
    for line in commits:
        commit, *parents = line.split()
        try:
            check_commit(commit, parents)
        except (ValueError, KeyError) as error:
            raise SystemExit(f'{commit[:12]}: {error}') from error
    print(f'Checked product versions in {len(commits)} commits')


if __name__ == '__main__':
    main()
