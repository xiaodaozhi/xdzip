# scripts/publish-release.py

"""Publish a complete verified immutable release, then download it again."""
import argparse
import json
from pathlib import Path
import re
import runpy
import subprocess
from release_protocol import reject_corresponding_source_archives, sha256, validate, validate_cli

ROOT = Path(__file__).resolve().parents[1]


def load_notes(path, version):
    source = path.read_text(encoding='utf-8')
    metadata = re.findall(r'^<!-- xdzip-release (\{[^\n]+\}) -->$', source, re.M)
    if len(metadata) != 1:
        raise ValueError('Release notes require one xdzip-release version/build header')
    identity = json.loads(metadata[0])
    if (set(identity) != {'version', 'build'} or type(identity['build']) is not int or
            identity['version'] != version['display_version'] or identity['build'] != version['build']):
        raise ValueError('Release notes version/build differs from VERSION.json')
    body = re.sub(r'\A(?:<!--[ \t]+[^\n]+[ \t]+-->[ \t]*\n\s*)+', '', source).strip()
    heading = '# xdzip ' + version['display_version']
    if not body.startswith(heading + '\n') or not body[len(heading):].strip():
        raise ValueError('Release notes require a matching heading and reviewed content')
    return body + '\n'


def comparable_notes(body):
    return body.replace('\r\n', '\n').rstrip()


def gh(*args, capture=False):
    return subprocess.run(['gh', *map(str, args)], check=True, text=True, encoding='utf-8', capture_output=capture).stdout


def require_release_state(state, tag, *, draft, prerelease):
    if (not isinstance(state, dict) or state.get('tagName') != tag or
            state.get('isDraft') is not draft or state.get('isPrerelease') is not prerelease):
        phase = 'draft' if draft else 'public'
        channel = 'prerelease' if prerelease else 'stable release'
        raise ValueError(f'{phase} release state for {tag} must match the expected {channel}; '
                         'a public release may already exist and requires owner review')


def read_release_state(tag, repository):
    return json.loads(gh('release', 'view', tag, '--repo', repository, '--json',
                         'tagName,isDraft,isPrerelease,assets,body', capture=True))


def require_latest_stable_release(tag, repository):
    releases = json.loads(gh('release', 'list', '--repo', repository, '--limit', '100',
                             '--exclude-drafts', '--exclude-pre-releases',
                             '--json', 'tagName,isLatest,isPrerelease', capture=True))
    if not any(isinstance(release, dict) and release.get('tagName') == tag and
               release.get('isLatest') is True and release.get('isPrerelease') is False
               for release in releases):
        raise ValueError(f'Stable release {tag} is not marked as the latest public release')


def checksums(directory):
    reject_corresponding_source_archives(directory.iterdir())
    expected = {}
    for line in (directory/'SHA256SUMS').read_text().splitlines():
        digest, name = line.split('  ', 1)
        path = directory/name
        if (path.parent != directory or path.is_symlink() or not path.is_file()
                or name in expected or sha256(path) != digest):
            raise ValueError('Invalid complete release checksum set')
        expected[name] = digest
    if set(expected) != {path.name for path in directory.iterdir() if path.is_file() and path.name != 'SHA256SUMS'}:
        raise ValueError('Checksums do not cover every attachment')
    return expected


def validate_intel_update(directory, desktop, *, authenticated):
    intel = validate(json.loads((directory/'release-intel.json').read_bytes()), directory, intel=True)
    cli = validate_cli(json.loads((directory/'cli-release-intel.json').read_bytes()), directory, intel=True)
    for item in (intel, cli):
        if any(item[key] != desktop[key] for key in ('commit', 'version', 'build', 'channel', 'tag', 'repository')):
            raise ValueError('Intel and existing release identities disagree')
    if authenticated:
        from release_updates import verify_release_updates, verify_cli_updates
        verify_release_updates(directory, intel, intel=True)
        verify_cli_updates(directory, intel, intel=True)
    return intel


def download_checked(tag, repository, destination, directory, expected):
    destination.mkdir()
    gh('release', 'download', tag, '--repo', repository, '--dir', destination)
    if ((destination/'SHA256SUMS').read_bytes() != (directory/'SHA256SUMS').read_bytes()
            or expected != checksums(destination)):
        raise ValueError('Downloaded attachment hash mismatch')
    validate(json.loads((destination/'release.json').read_text()), destination)


def validate_windows_x86(directory, desktop, *, authenticated):
    for component, validator in (('release', validate), ('cli-release', validate_cli)):
        path = directory/(component + '-windows-x86.json')
        manifest = validator(json.loads(path.read_bytes()), directory, windows_x86=True)
        if any(manifest[key] != desktop[key] for key in ('commit', 'version', 'build', 'channel', 'tag', 'repository')):
            raise ValueError('Windows x86 and existing release identities disagree')
    if authenticated:
        from release_updates import verify_windows_x86_updates
        verify_windows_x86_updates(directory)
    elif any(directory.glob('*-windows-x86.json.sig')):
        raise ValueError('Candidate download must contain unsigned Windows x86 manifests')


def public_check(args, prerelease, work, directory, expected):
    require_release_state(read_release_state(args.tag, args.repository), args.tag,
                          draft=False, prerelease=prerelease)
    download_checked(args.tag, args.repository, work/'public-download', directory, expected)
    require_release_state(read_release_state(args.tag, args.repository), args.tag,
                          draft=False, prerelease=prerelease)
    if not prerelease:
        require_latest_stable_release(args.tag, args.repository)
    print('Published and downloaded all assets with matching hashes: '+args.tag)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--include-intel', action='store_true')
    parser.add_argument('--include-windows-x86', action='store_true')
    parser.add_argument('--directory', type=Path)
    parser.add_argument('--tag')
    parser.add_argument('--repository')
    parser.add_argument('--notes-file', type=Path, help='Reviewed version-specific notes; defaults to release-notes/<version>.md')
    parser.add_argument('--check-notes', action='store_true', help='Validate notes without contacting GitHub')
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument('--draft-only', action='store_true')
    modes.add_argument('--defer-public-check', action='store_true')
    modes.add_argument('--verify-public', action='store_true')
    modes.add_argument('--verify-candidate', action='store_true')
    args = parser.parse_args()
    if args.verify_candidate:
        directory = args.directory.resolve()
        checksums(directory)
        desktop = validate(json.loads((directory/'release.json').read_bytes()), directory)
        cli = validate_cli(json.loads((directory/'cli-release.json').read_bytes()), directory)
        commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
        if (desktop['commit'] != commit or any(cli[key] != desktop[key]
                for key in ('commit', 'version', 'build', 'channel', 'tag', 'repository'))):
            raise ValueError('Candidate changed source or product identity')
        if args.include_intel:
            validate_intel_update(directory, desktop, authenticated=False)
        if args.include_windows_x86:
            validate_windows_x86(directory, desktop, authenticated=False)
        if any((directory/name).exists() for name in ('release.json.sig', 'cli-release.json.sig',
                                                       'appcast.xml', 'macos-update.json', 'release-intel.json.sig',
                                                       'cli-release-intel.json.sig', 'appcast-intel.xml', 'macos-update-intel.json')):
            raise ValueError('Candidate download must contain unsigned assets')
        print('Downloaded unsigned candidate and verified all attachment hashes')
        return
    version = runpy.run_path(str(ROOT/'scripts/sync-version.py'))['version_info']()
    if args.tag and args.tag != 'v'+version['display_version']:
        raise ValueError('This workflow only publishes the exact configured version tag')
    if version['channel'] not in {'alpha', 'beta', 'rc', 'stable'}:
        raise ValueError('Development channel builds cannot be published')
    prerelease = version['channel'] != 'stable'
    reviewed = load_notes(args.notes_file or ROOT/'release-notes'/(version['display_version']+'.md'), version)
    if args.check_notes:
        print('Version-specific release notes verified: '+version['display_version'])
        return
    if not args.tag or not args.repository:
        parser.error('--tag and --repository are required for publishing')
    if args.directory:
        reject_corresponding_source_archives(args.directory.resolve().iterdir())
    work = ROOT/'build/release-publish'
    work.mkdir(parents=True, exist_ok=True)
    notes = work/'notes.md'
    notes.write_text(reviewed, encoding='utf-8')
    if args.verify_public:
        if not args.directory:
            parser.error('--verify-public requires a signed asset directory')
        directory = args.directory.resolve()
        if args.include_intel or args.include_windows_x86:
            desktop = validate(json.loads((directory/'release.json').read_bytes()), directory)
        if args.include_intel:
            validate_intel_update(directory, desktop, authenticated=True)
        if args.include_windows_x86:
            validate_windows_x86(directory, desktop, authenticated=True)
        public_check(args, prerelease, work, directory, checksums(directory))
        return
    query = subprocess.run(['gh', 'release', 'view', args.tag, '--repo', args.repository, '--json',
                            'tagName,isDraft,isPrerelease,assets,body'],
                           capture_output=True, text=True, encoding='utf-8')
    if query.returncode:
        create_args = ['release', 'create', args.tag, '--repo', args.repository, '--verify-tag', '--draft']
        if prerelease:
            create_args.append('--prerelease')
        create_args.extend(['--title', 'xdzip '+version['display_version'], '--notes-file', notes])
        gh(*create_args)
        state = read_release_state(args.tag, args.repository)
    else:
        state = json.loads(query.stdout)
    already_public = isinstance(state, dict) and state.get('isDraft') is False
    if already_public and not args.defer_public_check:
        raise ValueError('Public release is immutable; publish a new version for revisions')
    require_release_state(state, args.tag, draft=not already_public, prerelease=prerelease)
    if comparable_notes(state['body']) != comparable_notes(reviewed):
        raise ValueError('Draft notes differ from the reviewed file; reconcile them explicitly before publishing')
    if args.draft_only: return
    if not args.directory: raise ValueError('Missing complete asset directory')
    directory = args.directory.resolve()
    manifest = validate(json.loads((directory/'release.json').read_text(encoding='utf-8')), directory)
    from release_updates import verify_release_updates, verify_cli_updates
    verify_release_updates(directory, manifest)
    verify_cli_updates(directory, manifest)
    if args.include_intel:
        validate_intel_update(directory, manifest, authenticated=True)
    if args.include_windows_x86:
        validate_windows_x86(directory, manifest, authenticated=True)
    if manifest['tag'] != args.tag or manifest['repository'] != args.repository:
        raise ValueError('Release identity mismatch')
    expected = checksums(directory)
    if already_public:
        # A retry after a successful edit may only continue with identical bytes.
        public_check(args, prerelease, work, directory, expected)
        return
    # Reruns may replace private draft assets. Public assets are never replaced.
    for asset in state['assets']:
        gh('release', 'delete-asset', args.tag, asset['name'], '--repo', args.repository, '--yes')
    files = sorted(path for path in directory.iterdir() if path.is_file())
    gh('release', 'upload', args.tag, *files, '--repo', args.repository)
    download_checked(args.tag, args.repository, work/'draft-download', directory, expected)
    publish_args = ['release', 'edit', args.tag, '--repo', args.repository, '--draft=false',
                    '--notes-file', notes]
    publish_args.extend(['--prerelease', '--latest=false'] if prerelease else ['--latest'])
    gh(*publish_args)
    if args.defer_public_check:
        require_release_state(read_release_state(args.tag, args.repository), args.tag,
                              draft=False, prerelease=prerelease)
    else:
        public_check(args, prerelease, work, directory, expected)


if __name__ == '__main__': main()
