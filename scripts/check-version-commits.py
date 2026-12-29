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
from urllib.request import urlopen

sync = runpy.run_path(str(Path(__file__).with_name('sync-version.py')))
validate, next_version = sync['validate'], sync['next_version']
CHANNELS = ('development', 'alpha', 'beta', 'rc', 'stable')
CARGO_FILES = {'Cargo.toml', 'Cargo.lock'}


def product_input(path):
    item = PurePosixPath(path)
    if ('tests' in item.parts or item.name == 'tests.rs'
            or path.endswith(('_tests.rs', '_test.rs', '.md'))):
        return False
    return path.startswith(('apps/desktop/', 'crates/', 'tools/native-codec/', 'tools/image-preview/',
                            'resources/', 'cmake/', 'third_party/', 'patches/')) or path in {
        'CMakeLists.txt', 'specs/engineering/archive-formats.json', 'specs/engineering/inspector-properties.json',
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


@cache
def cargo_inputs(commit):
    """Compare parsed inputs, ignoring only the validated workspace version fields."""
    expected = version(commit)['display_version']
    manifest = tomllib.loads(git('show', f'{commit}:Cargo.toml'))
    lock = tomllib.loads(git('show', f'{commit}:Cargo.lock'))
    local = [p for p in lock['package'] if 'source' not in p and p['name'].startswith('xdzip-')]
    records = [manifest['workspace']['package'], *local]
    if not local or any(p.get('version') != expected for p in records):
        raise ValueError(f'synchronize Cargo.toml and Cargo.lock with {expected} in this commit')
    for record in records:
        del record['version']
    return manifest, lock


def check_reissue(parent, current):
    old = version(parent)
    if old['channel'] == 'stable':
        valid = current['version'] == next_version(old['version'], 'patch')
    else:
        valid = (current['version'] == old['version'] and order(current)[2] == order(old)[2] + 1)
    if not valid or current['channel'] != old['channel'] or old['channel'] == 'development':
        raise ValueError('release-reissue requires the next patch or prerelease in the same channel')

    tag = 'v' + old['display_version']
    source = git('rev-parse', '--verify', f'refs/tags/{tag}^{{commit}}').strip()
    if version(source) != old or git('merge-base', source, parent).strip() != source:
        raise ValueError(f'{tag} must match the previous identity and be an ancestor')
    # A local tag alone is not evidence of publication. Read public metadata only.
    try:
        with urlopen(f'https://api.github.com/repos/xiaodaozhi/xdzip/releases/tags/{tag}', timeout=15) as response:
            release = json.load(response)
    except OSError as error:
        raise ValueError(f'cannot confirm published GitHub release {tag}: {error}') from error
    if (release.get('tag_name') != tag or release.get('draft') is not False
            or not release.get('published_at') or release.get('prerelease') != (old['channel'] != 'stable')):
        raise ValueError(f'release-reissue requires a published GitHub release for {tag}')


def check_failed_retry(parent, current, run_id):
    old = version(parent)
    if (old['channel'] != 'stable' or current['channel'] != old['channel']
            or current['version'] != next_version(old['version'], 'patch')):
        raise ValueError('failed-release-retry requires the next stable patch')
    tag = 'v' + old['display_version']
    source = git('rev-parse', '--verify', f'refs/tags/{tag}^{{commit}}').strip()
    if version(source) != old or git('merge-base', source, parent).strip() != source:
        raise ValueError('failed release tag must match prior version and be an ancestor')
    if not re.fullmatch(r'[1-9][0-9]*', run_id or ''):
        raise ValueError('failed-release-retry requires Failed-Release-Run trailer')
    def api(path, paginate=False):
        args = ['gh', 'api'] + (['--paginate'] if paginate else []) + [path]
        try:
            raw = subprocess.check_output(args, stderr=subprocess.DEVNULL).decode()
            if not paginate:
                return json.loads(raw)
            pages, decoder = [], json.JSONDecoder()
            while raw.strip():
                raw = raw.lstrip()
                page, end = decoder.raw_decode(raw)
                pages.append(page)
                raw = raw[end:]
            return pages
        except (OSError, subprocess.CalledProcessError, ValueError) as error:
            raise ValueError('authenticated GitHub evidence unavailable') from error
    base = 'repos/xiaodaozhi/xdzip/'
    run = api(base + 'actions/runs/' + run_id)
    if (run.get('path') != '.github/workflows/release.yml' or run.get('event') != 'workflow_dispatch'
            or run.get('head_branch') != 'main' or run.get('head_sha') != source
            or run.get('status') != 'completed' or run.get('conclusion') != 'failure'):
        raise ValueError('failed run does not match the frozen source and formal workflow')
    job_pages = api(base + 'actions/runs/' + run_id + '/jobs?per_page=100', True)
    jobs = [job for page in job_pages for job in page['jobs']]
    for name in ('resolve', 'draft'):
        if not any(j.get('name') == name and j.get('status') == 'completed'
                   and j.get('conclusion') == 'success' for j in jobs):
            raise ValueError('failed run lacks successful resolve and draft jobs')
    releases = [r for page in api(base + 'releases?per_page=100', True) for r in page
                if r.get('tag_name') == tag]
    if len(releases) != 1 or releases[0].get('draft') is not True or releases[0].get('published_at') is not None:
        raise ValueError('prior tag must have exactly one unpublished draft release')


def check_exception(reason, parent, current, run_id=None):
    old = version(parent)
    if reason == 'channel-promotion':
        if current['version'] != old['version'] or order(current)[1] <= order(old)[1]:
            raise ValueError('channel-promotion must advance the channel on the same base version')
    elif reason == 'release-reissue':
        check_reissue(parent, current)
    elif reason == 'failed-release-retry':
        check_failed_retry(parent, current, run_id)
    elif reason:
        raise ValueError(f'unsupported Version-Reason: {reason}')
    else:
        raise ValueError('version increment without a product change')


def check_increment(previous, current):
    highest = max(previous, key=order)
    choices = {next_version(highest['version'], part) for part in ('major', 'minor', 'patch')}
    if current['version'] not in choices:
        raise ValueError('bump major.minor.patch once in the functional commit')


def check_commit(commit, parents):
    current = version(commit)
    previous = [version(p) for p in parents]
    trailers = git('show', '-s', '--format=%(trailers:only,unfold)', commit)
    reasons = re.findall(r'^Version-Reason:[ \t]*(.*)$', trailers, re.I | re.M)
    exempt = re.search(r'^No-Product-Change:[ \t]*\S', trailers, re.I | re.M)
    if len(reasons) > 1 or (reasons and not reasons[0].strip()):
        raise ValueError('expected one nonempty Version-Reason')
    reason = reasons[0].strip() if reasons else None
    runs = re.findall(r'^Failed-Release-Run:[ \t]*(.*)$', trailers, re.I | re.M)
    if len(runs) > 1 or (runs and reason != 'failed-release-retry'):
        raise ValueError('invalid Failed-Release-Run trailer')

    if len(parents) == 2:
        base = version(git('merge-base', *parents).strip())
        advanced = [p for p in previous if p != base]
        if reason or exempt:
            raise ValueError('merge versions are determined by the parents')
        cargo_inputs(commit)
        if len(advanced) < 2:
            if current != (advanced or [base])[0]:
                raise ValueError('merge must retain the version of the only advanced side or the base')
            return
        # Two independent bumps can use identical values and merge cleanly.
        product = True
    elif len(parents) == 1:
        parent = parents[0]
        paths = set(git('diff', '--no-renames', '--name-only', '-z', parent, commit).split('\0'))
        product_paths = {path for path in paths if product_input(path)}
        if ('apps/desktop/CMakeLists.txt' in product_paths and desktop_test_timeout_only(parent, commit)):
            product_paths.remove('apps/desktop/CMakeLists.txt')
        product = bool(product_paths)
        if paths & CARGO_FILES or current != previous[0]:
            product |= cargo_inputs(commit) != cargo_inputs(parent)
        if exempt:
            if reason or current != previous[0]:
                raise ValueError('No-Product-Change cannot accompany a version increment or Version-Reason')
            print(f'{commit[:12]} review No-Product-Change in commit message')
            return
        if reason and (product or current == previous[0]):
            raise ValueError('Version-Reason is only for non-functional version transitions')
        if not product and current == previous[0]:
            return
    else:
        raise ValueError('expected a normal commit or a two-parent merge')

    if product and any(current['version'] == p['version'] for p in previous):
        raise ValueError('bump major.minor.patch and build in the functional commit')
    if order(current) <= max(map(order, previous)) or current['build'] != max(p['build'] for p in previous) + 1:
        raise ValueError('advance both product version and build, incrementing the highest build by one')
    if product:
        check_increment(previous, current)
    else:
        check_exception(reason, parents[0], current, runs[0].strip() if runs else None)


def release_base(tag):
    head = git('rev-parse', 'HEAD').strip()
    current = version(head)
    if current['channel'] == 'development':
        raise ValueError('development builds cannot be released')
    if tag is not None:
        if tag != 'v' + current['display_version']:
            raise ValueError('release tag must match the product version')
        if git('rev-parse', '--verify', f'refs/tags/{tag}^{{commit}}').strip() != head:
            raise ValueError('release tag does not point to HEAD')
    cargo_inputs(head)
    # A notes commit or JSON reformat must not conceal the original increment.
    for commit in git('log', '--first-parent', '--format=%H', '--', 'VERSION.json').splitlines():
        parent = git('rev-parse', f'{commit}^1').strip()
        if version(parent) != current:
            return parent
    raise ValueError('no product version origin found')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('base', nargs='?', help='exclusive base revision, usually origin/main or the pre-push SHA')
    mode.add_argument('--release-candidate', action='store_true', help='check the committed candidate before tagging')
    mode.add_argument('--release-tag', help='check the tagged HEAD from its version increment through freeze')
    args = parser.parse_args()
    commit = 'HEAD'
    try:
        base = args.base if args.base is not None else release_base(args.release_tag)
        commits = git('rev-list', '--reverse', '--parents', f'{base}..HEAD').splitlines()
        for line in commits:
            commit, *parents = line.split()
            check_commit(commit, parents)
    except (ValueError, KeyError, subprocess.CalledProcessError) as error:
        raise SystemExit(f'{commit[:12]}: {error}') from error
    print(f'Checked product versions in {len(commits)} commits')


if __name__ == '__main__':
    main()
