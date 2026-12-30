#!/usr/bin/env python3
"""Select the immutable inputs from a completed, fully verified formal Release."""
import json
import os
import re
import subprocess

from store_github import artifacts, run
from store_assets import require

LANES = ('windows-2022', 'ubuntu-24.04', 'macos-15', 'macos-15-intel')
ARTIFACTS = tuple(f'release-{kind}-{platform}'
                  for kind in ('build-identity', 'verified', 'session-verified')
                  for platform in ('Windows', 'Linux', 'macOS', 'macOS-X64'))


def select_artifacts(record, jobs, items, msix_version, *, windows_x86=False):
    require(record['status'] == 'completed' and record['conclusion'] == 'success',
            'The original run must be completed successfully')
    require(record['event'] == 'workflow_dispatch', 'Expected a manually dispatched formal Release')
    passed = {j['name'] for j in jobs if j['conclusion'] == 'success'}
    required = {'resolve', 'draft', 'contracts', 'store-msix'} | {
        f'{stage} ({lane})' for stage in ('native', 'verify', 'native-sessions') for lane in LANES
    }
    if windows_x86:
        required.add('Windows x86 release acceptance')
    require(required <= passed, 'Original run is missing successful release prerequisites')
    skipped = {j['name'] for j in jobs if j['conclusion'] == 'skipped'}
    require({'sign', 'publish', 'verify-public', 'store-ready'} <= skipped,
            'Recovery is only for a Release whose publication jobs were skipped')
    names = [*ARTIFACTS, 'release-snap-amd64']
    if windows_x86:
        names.append('release-verified-Windows-X86')
    msix_pattern = re.compile(r'windows-store-msix-' + re.escape(msix_version) + r'-[1-9][0-9]*')
    msix = [a['name'] for a in items if msix_pattern.fullmatch(a['name'])]
    require(len(msix) == 1, 'Expected exactly one original MSIX')
    selected = {}
    for name in [*names, msix[0]]:
        matches = [a for a in items if a['name'] == name]
        require(len(matches) == 1, f'Expected a unique artifact named {name}')
        item = matches[0]
        require(not item['expired'] and item['workflow_run']['id'] == record['id']
                and item['workflow_run']['head_sha'] == record['head_sha']
                and re.fullmatch(r'sha256:[a-f0-9]{64}', item.get('digest') or ''),
                f'Cannot authenticate artifact {name}')
        selected[name] = item['id']
        print(f"{name} {item['id']} {item['digest']}")
    require(len(set(selected.values())) == len(selected), 'Duplicate artifact IDs')
    return selected, msix[0]


def main():
    from store_github import api

    run_id = os.environ['RECOVERY_RUN']
    revision = os.environ['FROZEN_REVISION']
    tag = os.environ['RELEASE_TAG']
    require(re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+', tag), 'Expected a stable release tag')
    require(revision == subprocess.check_output(
        ['git', 'rev-parse', f'refs/tags/{tag}^{{commit}}'], text=True).strip(), 'Frozen tag mismatch')
    info = json.loads(subprocess.check_output(['git', 'show', revision + ':VERSION.json']))
    require(info['version'] == tag[1:] and info['channel'] == 'stable', 'Tag version mismatch')
    record = run(run_id, ['release.yml'])
    for before, after in ((revision, record['head_sha']), (record['head_sha'], 'HEAD')):
        subprocess.run(['git', 'merge-base', '--is-ancestor', before, after], check=True)
    jobs = api(f'actions/runs/{run_id}/jobs?filter=latest&per_page=100')
    require(jobs['total_count'] == len(jobs['jobs']), 'Incomplete original job list')
    windows_x86 = os.environ.get('INCLUDE_WINDOWS_X86') == 'true'
    selected, msix = select_artifacts(record, jobs['jobs'], artifacts(run_id), f"1.0.{info['build']}.0",
                                      windows_x86=windows_x86)
    names = (*ARTIFACTS, 'release-verified-Windows-X86') if windows_x86 else ARTIFACTS
    with open(os.environ['GITHUB_OUTPUT'], 'a', encoding='utf-8') as output:
        for key, value in dict(ids=','.join(str(selected[n]) for n in names),
                               snap_id=selected['release-snap-amd64'], msix_id=selected[msix],
                               source_run=record['id'], source_attempt=record['run_attempt']).items():
            print(f'{key}={value}', file=output)


if __name__ == '__main__':
    main()
