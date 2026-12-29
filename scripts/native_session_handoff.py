"""Transfer the compiled native-session runtime within the same release run."""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import platform
import posixpath
import re
import tarfile
import time

import release_handoff

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / 'build'
HANDOFF = BUILD / 'native-session-handoff'
ARCHIVE = 'native-session-input.tar.gz'
RECEIPT = 'receipt.json'
QT_FOLDER = {'windows': 'msvc2022_64', 'linux': 'gcc_64', 'macos': 'macos', 'macos-intel': 'macos'}


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def system_name():
    name = release_handoff.PLATFORMS[platform.system()]
    return 'macos-intel' if name == 'macos' and os.environ.get('XDZIP_MACOS_INTEL_CI') == '1' else name


def paths(system, qt):
    desktop = BUILD / 'desktop/apps/desktop'
    suffix = '.exe' if system == 'windows' else ''
    required = [desktop / ('xdzip-browser-tests' + suffix), desktop / ('xdzip-shell-tests' + suffix),
                desktop / 'm2-flat.zip', desktop / 'm2-hierarchical.zip', desktop / 'readonly-fixtures',
                desktop / ('xdzip-image-preview' + suffix), desktop / ('xdzip-native-codec' + suffix)]
    if system in ('macos', 'macos-intel'):
        required.extend([desktop / 'xdzip.app',
                         BUILD / 'toolchain/Sparkle/2.10.0-xdzip-proxy.2/Sparkle.framework'])
    else:
        required.extend([desktop / ('xdzip' + suffix), desktop / 'cli'])
        if system == 'windows':
            required.extend([desktop / 'xdzip-shell.dll', desktop / 'xdzip-association.exe'])
    for path in required:
        if not path.exists():
            raise ValueError('Missing native-session input: ' + path.name)
    # SDK inputs are binary runtime components, not corresponding-source archives.
    qt_paths = [qt / 'plugins', qt / 'qml']
    if system == 'windows':
        qt_paths += sorted((qt / 'bin').glob('*.dll'))
    elif system == 'linux':
        qt_paths += sorted((qt / 'lib').glob('*.so*'))
    else:
        qt_paths += sorted((qt / 'lib').glob('*.framework'))
        qt_paths += sorted((qt / 'lib').glob('*.dylib'))
    if not all(path.exists() for path in qt_paths) or len(qt_paths) <= 2:
        raise ValueError('Missing native-session Qt runtime')
    return required, qt_paths


def pack(qt, system):
    started = time.monotonic()
    if os.environ.get('RUNNER_ARCH') != release_handoff.ARCHITECTURES[system]:
        raise ValueError('Native session pack requires native runner architecture')
    qt = qt.resolve(strict=True)
    expected_qt = (Path(os.environ['RUNNER_TEMP']) / 'Qt/6.8.2' / QT_FOLDER[system]).resolve()
    if qt != expected_qt:
        raise ValueError('Unexpected Qt SDK location')
    identity = release_handoff.identity(system)
    workspace, qt_files = paths(system, qt)
    HANDOFF.mkdir(parents=True, exist_ok=False)
    archive = HANDOFF / ARCHIVE
    def runtime_only(member):
        parts = PurePosixPath(member.name).parts
        if (parts[0] == 'qt' or 'Sparkle.framework' in parts) and (any(part in ('Headers', 'PrivateHeaders', 'Modules') for part in parts)
                                 or member.name.endswith(('.prl', '.a'))):
            return None
        return member

    with tarfile.open(archive, 'w:gz', compresslevel=1) as writer:
        for path in workspace:
            writer.add(path, arcname='workspace/' + path.relative_to(ROOT).as_posix(), filter=runtime_only)
        for path in qt_files:
            writer.add(path, arcname='qt/' + path.relative_to(qt).as_posix(), filter=runtime_only)
    receipt = {**identity, 'workspace': str(ROOT.resolve()), 'qt_prefix': str(qt),
               'archive_sha256': digest(archive), 'archive_bytes': archive.stat().st_size}
    (HANDOFF / RECEIPT).write_text(json.dumps(receipt, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'status': 'packed', 'bytes': receipt['archive_bytes'],
                      'elapsed_seconds': round(time.monotonic() - started, 3)}), flush=True)


def validate_member(member, roots, seen):
    name = PurePosixPath(member.name)
    parts = name.parts
    if (not parts or parts[0] not in roots or name.is_absolute() or '..' in parts or
            '\\' in member.name or ':' in member.name or name.as_posix().casefold() in seen or
            not (member.isfile() or member.isdir() or member.issym() or member.islnk())):
        raise ValueError('Invalid native-session archive member')
    desktop = ('workspace', 'build', 'desktop', 'apps', 'desktop')
    sparkle = ('workspace', 'build', 'toolchain', 'Sparkle', '2.10.0-xdzip-proxy.2', 'Sparkle.framework')
    if parts[0] == 'workspace' and tuple(parts[:5]) != desktop and tuple(parts[:6]) != sparkle:
        raise ValueError('Invalid native-session workspace path')
    seen.add(name.as_posix().casefold())
    if member.issym() or member.islnk():
        target = PurePosixPath(member.linkname)
        if target.is_absolute() or '\\' in member.linkname or ':' in member.linkname:
            raise ValueError('Invalid native-session archive link')
        joined = posixpath.normpath(posixpath.join(str(name.parent), member.linkname)) if member.issym() else posixpath.normpath(member.linkname)
        permitted = ('/'.join(sparkle) if tuple(parts[:6]) == sparkle else '/'.join(desktop)) if parts[0] == 'workspace' else 'qt'
        if joined != permitted and not joined.startswith(permitted + '/'):
            raise ValueError('Native-session archive link escapes its root')


def seal(system):
    receipt = json.loads((HANDOFF / RECEIPT).read_bytes())
    if any(receipt.get(key) != value for key, value in release_handoff.identity(system).items()):
        raise ValueError('Native-session input belongs to a different run')
    built = release_handoff.read_receipt(release_handoff.HANDOFF, system)
    if not re.fullmatch(r'[a-f0-9]{64}', built.get('archive_sha256', '')):
        raise ValueError('Invalid native package identity')
    if digest(HANDOFF / ARCHIVE) != receipt['archive_sha256']:
        raise ValueError('Native-session input checksum differs')
    receipt['producer'] = built['producer'] = release_handoff.validate_producer(release_handoff.producer())
    built['input_sha256'] = receipt['archive_sha256']
    release_handoff.write_receipt(release_handoff.HANDOFF, built)
    receipt['package_sha256'] = built['archive_sha256']
    (HANDOFF / RECEIPT).write_text(json.dumps(receipt, indent=2) + '\n', encoding='utf-8')


def unpack(system):
    started = time.monotonic()
    if os.environ.get('RUNNER_ARCH') != release_handoff.ARCHITECTURES[system]:
        raise ValueError('Native session requires native runner architecture')
    receipt = json.loads((HANDOFF / RECEIPT).read_bytes())
    if any(receipt.get(key) != value for key, value in release_handoff.identity(system).items()):
        raise ValueError('Native-session input belongs to a different run, commit or platform')
    if os.environ.get('GITHUB_WORKFLOW') != 'Release native session checks':
        release_handoff.check_seal(HANDOFF, receipt)
    qt = (Path(os.environ['RUNNER_TEMP']) / 'Qt/6.8.2' / QT_FOLDER[system]).resolve()
    if not re.fullmatch(r'[a-f0-9]{64}', receipt.get('package_sha256', '')):
        raise ValueError('Unsealed native-session input')
    if receipt.get('workspace') != str(ROOT.resolve()) or receipt.get('qt_prefix') != str(qt):
        raise ValueError('Compiled native-session inputs require the original workspace and SDK paths')
    archive = HANDOFF / ARCHIVE
    if archive.stat().st_size != receipt.get('archive_bytes') or digest(archive) != receipt.get('archive_sha256'):
        raise ValueError('Native-session input checksum differs')
    if qt.exists() or (BUILD / 'desktop').exists() or (BUILD / 'toolchain/Sparkle').exists():
        raise ValueError('Native-session destination is already occupied')
    roots = {'workspace': ROOT.resolve(), 'qt': qt}
    seen = set()
    with tarfile.open(archive, 'r:gz') as reader:
        members = reader.getmembers()
        for member in members:
            validate_member(member, roots, seen)
        # Extract each root independently, with Python data filtering for links,
        # device nodes and unsafe permissions. No pre-existing destination is used.
        for label, root in roots.items():
            root.mkdir(parents=True, exist_ok=True)
            selected = [member for member in members if PurePosixPath(member.name).parts[0] == label]
            for member in selected:
                member.name = PurePosixPath(*PurePosixPath(member.name).parts[1:]).as_posix()
                if member.islnk():
                    member.linkname = PurePosixPath(*PurePosixPath(member.linkname).parts[1:]).as_posix()
                if member.name not in ('', '.'):
                    reader.extract(member, root, filter='data')
    print(json.dumps({'status': 'unpacked', 'bytes': receipt['archive_bytes'],
                      'elapsed_seconds': round(time.monotonic() - started, 3)}), flush=True)



def attest(system):
    receipt = json.loads((HANDOFF / RECEIPT).read_bytes())
    if any(receipt.get(key) != value for key, value in release_handoff.identity(system).items()):
        raise ValueError('Native-session input belongs to a different run')
    if not re.fullmatch(r'[a-f0-9]{64}', receipt.get('package_sha256', '')):
        raise ValueError('Unsealed native-session input')
    release_handoff.check_seal(HANDOFF, receipt)
    report_path = BUILD / 'review/native-sessions.json'
    check_report(system, report_path)
    output = BUILD / 'session-verified'
    output.mkdir()
    (output / report_path.name).write_bytes(report_path.read_bytes())
    result = {**release_handoff.identity(system), 'producer': release_handoff.validate_producer(receipt.get('producer')),
              'package_sha256': receipt['package_sha256'],
              'consumer_attempt': int(os.environ['GITHUB_RUN_ATTEMPT']),
              'input_receipt_sha256': digest(HANDOFF / RECEIPT),
              'input_sha256': receipt['archive_sha256'], 'report_sha256': digest(report_path), 'status': 'passed'}
    (output / RECEIPT).write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')


def check_report(system, report_path):
    report = json.loads(report_path.read_bytes())
    spec = importlib.util.spec_from_file_location('native_sessions', ROOT / 'scripts/check-native-sessions.py')
    native = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(native)
    platform_key = {'windows': 'win32', 'linux': 'linux', 'macos': 'darwin', 'macos-intel': 'darwin'}[system]
    cases = native.CASES + native.PLATFORM_CASES[platform_key]
    runs = report['browser_runs']
    groups = native.browser_groups(cases)
    if (report.get('status') != 'passed' or report.get('shell_status') != 'passed'
            or report.get('timed_out') is not False or report.get('cases') != cases
            or report.get('native_plugin') != {'win32': 'windows', 'linux': 'xcb', 'darwin': 'cocoa'}[platform_key]
            or [run['cases'] for run in runs] != [group for _, group in groups]):
        raise ValueError('Incomplete native-session coverage')
    if report.get('shell_cases') != native.SHELL_CASES:
        raise ValueError('Incomplete native shell coverage')
    shell_groups = report.get('shell_runs', [report['shell_run']])
    if (report['shell_run']['cases'] != native.SHELL_CASES
            or [run['cases'] for run in shell_groups] != [group for _, group in
                native.shell_groups(native.SHELL_CASES)]):
        raise ValueError('Incomplete native shell groups')
    extra = [report['shell_run'], *shell_groups]
    if platform_key == 'darwin':
        cocoa = report['cocoa_runs']
        if [run['cases'] for run in cocoa] != [native.COCOA_CONFLICT_CASES, native.COCOA_RESTORE_CASES,
                                                 native.COCOA_ENTRY_CASES]:
            raise ValueError('Incomplete Cocoa native-session coverage')
        extra += cocoa
    if any(run.get('exit_code') != 0 or run.get('timed_out') is not False for run in runs + extra):
        raise ValueError('Native-session group failed or timed out')


def probe_record(jobs, system, label, current, verified, session):
    suffix = {'windows': '', 'macos': '-arm', 'macos-intel': '-intel', 'linux': '-linux'}[system]
    build = jobs['native' + suffix]['outputs']
    directory = BUILD / 'downloaded' / ('release-build-identity-' + label)
    if (current['producer']['attempt'] != 1 or session.get('consumer_attempt') != 1
            or verified.get('consumer_attempt') != (2 if system == 'windows' else 1)
            or digest(directory / RECEIPT) != build['package_receipt']
            or verified.get('input_receipt_sha256') != build['package_receipt']
            or session.get('input_receipt_sha256') != build['session_receipt']):
        raise ValueError('Candidate did not reuse the original producer for ' + system)
    return dict(build=current, package_id=build['package_id'], session_id=build['session_id'],
                receipt_ids=[jobs[stage + suffix]['outputs']['receipt_id']
                             for stage in ('native', 'verify', 'native-sessions')],
                package_receipt_sha256=build['package_receipt'], session_receipt_sha256=build['session_receipt'],
                verify_attempt=verified['consumer_attempt'], session_attempt=session['consumer_attempt'],
                report_sha256=session['report_sha256'], assets=verified['verified'])


def gate():
    probe = json.loads(os.environ.get('XDZIP_RETRY_INPUTS') or 'null')
    audit = {}
    for system, label in release_handoff.HANDOFF_OS.items():
        verified = release_handoff.read_receipt(BUILD / 'downloaded' / ('release-verified-' + label), system)
        session = release_handoff.read_receipt(BUILD / 'downloaded' / ('release-session-verified-' + label), system)
        current = release_handoff.read_receipt(BUILD / 'downloaded' / ('release-build-identity-' + label), system)
        producer = release_handoff.validate_producer(current.get('producer'))
        report = BUILD / 'downloaded' / ('release-session-verified-' + label) / 'native-sessions.json'
        package = current.get('archive_sha256', '')
        if (not re.fullmatch(r'[a-f0-9]{64}', package) or verified.get('archive_sha256') != package
                or session.get('package_sha256') != package or session.get('status') != 'passed'
                or verified.get('producer') != producer or session.get('producer') != producer
                or not re.fullmatch(r'[a-f0-9]{64}', current.get('input_sha256', ''))
                or session.get('input_sha256') != current['input_sha256']
                or digest(report) != session.get('report_sha256')):
            raise ValueError('Native sessions and verified packages differ for ' + system)
        check_report(system, report)
        if probe is not None:
            audit[system] = probe_record(probe, system, label, current, verified, session)
    if probe is not None:
        (BUILD / 'retry-audit.json').write_text(json.dumps(audit, indent=2) + '\n', encoding='utf-8')
    print('Verified native-session and package identity for all four platforms')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=('pack', 'seal', 'unpack', 'attest', 'gate'))
    parser.add_argument('--qt-prefix', type=Path)
    args = parser.parse_args()
    if args.operation == 'gate':
        gate()
        return
    system = system_name()
    if args.operation == 'pack':
        if not args.qt_prefix:
            parser.error('pack requires --qt-prefix')
        pack(args.qt_prefix, system)
    elif args.operation == 'seal':
        seal(system)
        with open(os.environ['GITHUB_OUTPUT'], 'a', encoding='utf-8') as output:
            print('package_receipt=' + digest(release_handoff.HANDOFF / RECEIPT), file=output)
            print('session_receipt=' + digest(HANDOFF / RECEIPT), file=output)
    elif args.operation == 'unpack':
        unpack(system)
    else:
        attest(system)


if __name__ == '__main__':
    main()
