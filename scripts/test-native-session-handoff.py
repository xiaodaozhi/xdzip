#!/usr/bin/env python3
"""Focused checks for native-session release handoffs and identity gating."""
import json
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
        self.identity = lambda system: {'schema_version': 1, 'revision': 'a' * 40, 'run_id': '1',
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
        with patch.object(release_handoff, 'HANDOFF', release_dir):
            handoff.seal('windows')
        shutil.rmtree(self.build / 'desktop')
        shutil.rmtree(self.qt)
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
        (self.input / 'receipt.json').write_text(json.dumps({**self.identity('windows'),
                                                             'package_sha256': 'b' * 64,
                                                             'archive_sha256': 'a' * 64}))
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
        (self.input / 'receipt.json').write_text(json.dumps({**self.identity('macos-intel'),
                                                             'package_sha256': 'b' * 64,
                                                             'archive_sha256': 'a' * 64}))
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

    def test_gate_rejects_stale_or_failed_platform(self):
        for system, label in release_handoff.HANDOFF_OS.items():
            for prefix, extra in [('release-verified-', {'archive_sha256': 'b' * 64}),
                                  ('release-build-identity-', {'archive_sha256': 'b' * 64}),
                                  ('release-session-verified-', {'package_sha256': 'b' * 64,
                                                                  'report_sha256': 'c' * 64, 'status': 'passed'})]:
                directory = self.build / 'downloaded' / (prefix + label)
                directory.mkdir(parents=True)
                (directory / 'receipt.json').write_text(json.dumps({**self.identity(system), **extra}))
        handoff.gate()
        file = self.build / 'downloaded/release-session-verified-macOS-X64/receipt.json'
        receipt = json.loads(file.read_text())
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
