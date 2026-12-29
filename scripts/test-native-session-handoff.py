#!/usr/bin/env python3
"""Focused checks for native-session release handoffs and identity gating."""
import json
import runpy
import os
from pathlib import Path
import shutil
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import native_session_handoff as handoff
import release_handoff


class SessionHandoffTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / 'workspace'
        self.build = self.root / 'build'
        self.input = self.build / 'native-session-handoff'
        self.runner = Path(self.temp.name) / 'runner'
        self.qt = self.runner / 'Qt/6.8.2/msvc2022_64'
        self.root.mkdir()
        self.producer = dict(attempt=1, qt='6.8.2', qmake_sha256='d' * 64,
                             cmake_cache_sha256='e' * 64, desktop_build_sha256='f' * 64)
        self.enterContext(patch.dict(os.environ, GITHUB_RUN_ATTEMPT='2', XDZIP_RETRY_INPUTS=''))
        self.identity = lambda system: {'schema_version': 3, 'revision': 'a' * 40, 'run_id': '1',
                                        'repository': 'owner/repo', 'platform': system,
                                        'architecture': release_handoff.ARCHITECTURES[system]}
        for name, value in [('ROOT', self.root), ('BUILD', self.build), ('HANDOFF', self.input)]:
            item = patch.object(handoff, name, value)
            item.start()
            self.addCleanup(item.stop)
        item = patch.object(release_handoff, 'identity', side_effect=self.identity)
        item.start()
        self.addCleanup(item.stop)
        item = patch.dict(os.environ, {'RUNNER_TEMP': str(self.runner), 'RUNNER_ARCH': 'X64'})
        item.start()
        self.addCleanup(item.stop)

    def make_inputs(self):
        desktop = self.build / 'desktop/apps/desktop'
        desktop.mkdir(parents=True)
        for name in ('xdzip-browser-tests.exe', 'xdzip-shell-tests.exe', 'm2-flat.zip', 'm2-hierarchical.zip',
                     'xdzip-image-preview.exe', 'xdzip-native-codec.exe', 'xdzip.exe', 'xdzip-shell.dll',
                     'xdzip-association.exe'):
            (desktop / name).write_bytes(name.encode())
        for name in ('readonly-fixtures', 'cli'):
            (desktop / name).mkdir()
            (desktop / name / 'data').write_bytes(b'fixture')
        for name in ('plugins/platforms', 'qml/QtQuick', 'bin'):
            (self.qt / name).mkdir(parents=True)
        (self.qt / 'bin/Qt6Core.dll').write_bytes(b'qt')
        (self.qt / 'plugins/platforms/qwindows.dll').write_bytes(b'plugin')
        (self.qt / 'qml/QtQuick/qmldir').write_bytes(b'module')

    def test_round_trip_and_tampering(self):
        self.make_inputs()
        handoff.pack(self.qt, 'windows')
        release_dir = self.build / 'release-handoff'
        release_dir.mkdir()
        (release_dir / 'receipt.json').write_text(json.dumps({**self.identity('windows'),
                                                              'archive_sha256': 'b' * 64}))
        (self.build / 'desktop/desktop-build.json').write_text(json.dumps({
            'status': 'passed', 'qt_sdk': {'version': '6.8.2', 'qmake_sha256': 'd' * 64},
            'cmake_cache_sha256': 'e' * 64}))
        with patch.multiple(release_handoff, HANDOFF=release_dir, BUILD=self.build):
            handoff.seal('windows')
        current = json.loads((release_dir / 'receipt.json').read_bytes())
        self.assertEqual(current['producer']['attempt'], 2)
        self.assertEqual(current['input_sha256'], handoff.digest(self.input / handoff.ARCHIVE))
        shutil.rmtree(self.build / 'desktop')
        shutil.rmtree(self.qt)
        os.environ['XDZIP_HANDOFF_SHA256'] = handoff.digest(self.input/'receipt.json')
        handoff.unpack('windows')
        self.assertEqual((self.qt / 'plugins/platforms/qwindows.dll').read_bytes(), b'plugin')
        self.assertEqual((self.build / 'desktop/apps/desktop/xdzip.exe').read_bytes(), b'xdzip.exe')
        shutil.rmtree(self.build / 'desktop')
        shutil.rmtree(self.qt)
        with (self.input / handoff.ARCHIVE).open('ab') as stream:
            stream.write(b'bad')
        with self.assertRaisesRegex(ValueError, 'checksum'):
            handoff.unpack('windows')

    def test_rejects_archive_escape_and_duplicate(self):
        roots = {'workspace': self.root, 'qt': self.qt}
        for name in ('workspace/../../secret', 'workspace/README.md', 'qt/../outside', 'qt/C:/escape'):
            with self.subTest(name=name), self.assertRaises(ValueError):
                handoff.validate_member(tarfile.TarInfo(name), roots, set())
        link = tarfile.TarInfo('qt/plugins/escape')
        link.type, link.linkname = tarfile.SYMTYPE, '../../outside'
        with self.assertRaises(ValueError):
            handoff.validate_member(link, roots, set())
        seen = set()
        handoff.validate_member(tarfile.TarInfo('qt/plugins/X'), roots, seen)
        with self.assertRaises(ValueError):
            handoff.validate_member(tarfile.TarInfo('qt/plugins/x'), roots, seen)

    def test_attestation_requires_complete_native_coverage(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location('native_sessions',
                                                      Path(__file__).with_name('check-native-sessions.py'))
        native = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(native)
        self.input.mkdir(parents=True)
        (self.root / 'scripts').mkdir()
        shutil.copyfile(Path(__file__).with_name('check-native-sessions.py'),
                        self.root / 'scripts/check-native-sessions.py')
        (self.input / 'receipt.json').write_text(json.dumps({**self.identity('windows'), 'producer': self.producer,
                                                             'package_sha256': 'b' * 64,
                                                             'archive_sha256': 'a' * 64}))
        os.environ['XDZIP_HANDOFF_SHA256'] = handoff.digest(self.input/'receipt.json')
        review = self.build / 'review'
        review.mkdir()
        def run(cases): return {'cases': cases, 'exit_code': 0, 'timed_out': False}
        browser = [run(cases) for _, cases in native.browser_groups(native.CASES)]
        shell = [run(cases) for _, cases in native.shell_groups(native.SHELL_CASES)]
        report = {'status': 'passed', 'shell_status': 'passed', 'timed_out': False,
                  'cases': native.CASES, 'native_plugin': 'windows', 'browser_runs': browser,
                  'shell_cases': native.SHELL_CASES, 'shell_runs': shell, 'shell_run': run(native.SHELL_CASES)}
        output = review / 'native-sessions.json'
        output.write_text(json.dumps(report))
        handoff.attest('windows')
        receipt = json.loads((self.build / 'session-verified/receipt.json').read_text())
        self.assertEqual(receipt['package_sha256'], 'b' * 64)
        shutil.rmtree(self.build / 'session-verified')
        original_cases = report['browser_runs'][0]['cases']
        report['browser_runs'][0]['cases'] = original_cases[:-1]
        output.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'coverage'):
            handoff.attest('windows')
        report['browser_runs'][0]['cases'] = original_cases
        report['shell_run']['timed_out'] = True
        output.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'failed or timed out'):
            handoff.attest('windows')

    def test_intel_attestation_rejects_missing_or_failed_shell_group(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location('native_sessions', Path(__file__).with_name('check-native-sessions.py'))
        native = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(native)
        self.input.mkdir(parents=True)
        (self.root / 'scripts').mkdir()
        shutil.copyfile(Path(__file__).with_name('check-native-sessions.py'), self.root / 'scripts/check-native-sessions.py')
        (self.input / 'receipt.json').write_text(json.dumps({**self.identity('macos-intel'), 'producer': self.producer,
                                                             'package_sha256': 'b' * 64,
                                                             'archive_sha256': 'a' * 64}))
        os.environ['XDZIP_HANDOFF_SHA256'] = handoff.digest(self.input/'receipt.json')
        review = self.build / 'review'
        review.mkdir()
        def run(cases): return {'cases': cases, 'exit_code': 0, 'timed_out': False}
        browser = [run(cases) for _, cases in native.browser_groups(native.CASES)]
        shell = [run(cases) for _, cases in native.shell_groups(native.SHELL_CASES)]
        cocoa = [run(cases) for cases in (native.COCOA_CONFLICT_CASES, native.COCOA_RESTORE_CASES, native.COCOA_ENTRY_CASES)]
        report = {'status': 'passed', 'shell_status': 'passed', 'timed_out': False,
                  'cases': native.CASES, 'native_plugin': 'cocoa', 'browser_runs': browser,
                  'shell_cases': native.SHELL_CASES, 'shell_run': run(native.SHELL_CASES),
                  'shell_runs': shell, 'cocoa_runs': cocoa}
        output = review / 'native-sessions.json'
        output.write_text(json.dumps(report))
        handoff.attest('macos-intel')
        shutil.rmtree(self.build / 'session-verified')
        report['browser_runs'] = [*browser[:2], run(native.CASES[10:13]), *browser[7:]]
        output.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'Incomplete native-session coverage'):
            handoff.attest('macos-intel')
        report['browser_runs'] = browser
        report['shell_runs'] = shell[:-1]
        output.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'shell groups'):
            handoff.attest('macos-intel')
        report['shell_runs'] = [shell[0], run(shell[1]['cases'][:-1]), *shell[2:]]
        output.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'shell groups'):
            handoff.attest('macos-intel')
        report['shell_runs'] = shell
        report['shell_runs'][1]['timed_out'] = True
        output.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'failed or timed out'):
            handoff.attest('macos-intel')

    def test_rehearsal_demands_exact_attempts_and_independent_receipt_digests(self):
        for system, suffix in [('windows', ''), ('linux', '-linux'), ('macos', '-arm'), ('macos-intel', '-intel')]:
            label = release_handoff.HANDOFF_OS[system]
            directory = self.build/'downloaded'/('release-build-identity-' + label)
            directory.mkdir(parents=True)
            current = dict(producer=self.producer)
            release_handoff.write_receipt(directory, current)
            digest = handoff.digest(directory/'receipt.json')
            jobs = {'native' + suffix: dict(outputs=dict(package_id='1', session_id='2', receipt_id='3',
                                                 package_receipt=digest, session_receipt='f'*64)),
                    'verify' + suffix: dict(outputs=dict(receipt_id='4')),
                    'native-sessions' + suffix: dict(outputs=dict(receipt_id='5'))}
            verified = dict(consumer_attempt=2 if system == 'windows' else 1,
                            input_receipt_sha256=digest, verified={'fixture': 'e'*64})
            session = dict(consumer_attempt=1, input_receipt_sha256='f'*64, report_sha256='d'*64)
            result = handoff.probe_record(jobs, system, label, current, verified, session)
            self.assertEqual(result['receipt_ids'], ['3', '4', '5'])
            for target, fields in [(current, dict(producer=dict(self.producer, attempt=2))),
                                   (verified, dict(consumer_attempt=3)), (session, dict(consumer_attempt=2)),
                                   (verified, dict(input_receipt_sha256='a'*64)),
                                   (session, dict(input_receipt_sha256='b'*64))]:
                with patch.dict(target, fields), self.assertRaisesRegex(ValueError, 'original producer'):
                    handoff.probe_record(jobs, system, label, current, verified, session)

    def test_gate_rejects_stale_or_failed_platform(self):
        script = Path(__file__).with_name('check-native-sessions.py')
        (self.root / 'scripts').mkdir()
        shutil.copyfile(script, self.root / 'scripts' / script.name)
        native = runpy.run_path(str(script))

        def run(cases):
            return dict(cases=cases, exit_code=0, timed_out=False)

        shell = native['SHELL_CASES']
        plugins = {'windows': 'windows', 'linux': 'xcb', 'macos': 'cocoa', 'macos-intel': 'cocoa'}
        for system, label in release_handoff.HANDOFF_OS.items():
            for prefix, extra in [('release-verified-', {'archive_sha256': 'b' * 64}),
                                  ('release-build-identity-', {'archive_sha256': 'b' * 64}),
                                  ('release-session-verified-', {'package_sha256': 'b' * 64,
                                                                  'report_sha256': 'c' * 64, 'status': 'passed'})]:
                directory = self.build / 'downloaded' / (prefix + label)
                directory.mkdir(parents=True)
                if prefix == 'release-session-verified-':
                    report = directory / 'native-sessions.json'
                    cases = native['CASES'] + (native['PLATFORM_CASES']['linux'] if system == 'linux' else [])
                    report.write_text(json.dumps(dict(
                        cases=cases, status='passed', timed_out=False, native_plugin=plugins[system],
                        browser_runs=[run(group) for _, group in native['browser_groups'](cases)],
                        shell_status='passed', shell_cases=shell, shell_run=run(shell),
                        shell_runs=[run(group) for _, group in native['shell_groups'](shell)],
                        cocoa_runs=[run(native['COCOA_' + key + '_CASES']) for key in ('CONFLICT', 'RESTORE', 'ENTRY')]
                    )))
                    extra['report_sha256'] = handoff.digest(report)
                release_handoff.write_receipt(directory, {**self.identity(system), **extra,
                                                          'producer': self.producer, 'input_sha256': 'a' * 64})
        handoff.gate()
        file = self.build / 'downloaded/release-session-verified-macOS-X64/receipt.json'
        receipt = json.loads(file.read_text())
        report = file.with_name('native-sessions.json')
        original = report.read_bytes()
        forged = json.loads(original)
        forged['browser_runs'].pop()
        report.write_text(json.dumps(forged))
        file.write_text(json.dumps({**receipt, 'report_sha256': handoff.digest(report)}))
        with self.assertRaisesRegex(ValueError, 'Incomplete native-session'):
            handoff.gate()
        report.write_bytes(original)
        for fields in [dict(producer=dict(self.producer, attempt=2)), dict(input_sha256='f' * 64),
                       dict(report_sha256='0' * 64), dict(run_id='99'), dict(schema_version=1),
                       dict(producer=dict(self.producer, qmake_sha256='a' * 64))]:
            file.write_text(json.dumps({**receipt, **fields}))
            with self.assertRaises(ValueError):
                handoff.gate()
        with self.assertRaises(ValueError):
            release_handoff.validate_producer(dict(self.producer, attempt=3))
        receipt['package_sha256'] = 'd' * 64
        file.write_text(json.dumps(receipt))
        with self.assertRaisesRegex(ValueError, 'macos-intel'):
            handoff.gate()
        receipt['package_sha256'], receipt['status'] = 'b' * 64, 'failed'
        file.write_text(json.dumps(receipt))
        with self.assertRaisesRegex(ValueError, 'macos-intel'):
            handoff.gate()


if __name__ == '__main__':
    unittest.main()
