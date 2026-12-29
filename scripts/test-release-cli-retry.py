"""Relocate an owned Linux CLI fixture through the production handoff entry points."""
from argparse import Namespace
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import cli
import release_handoff as handoff

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(sys.platform == 'linux', 'Linux release fixture')
class PackageRetry(unittest.TestCase):
    def command(self, cwd, *args, fail=None):
        result = subprocess.run(args, cwd=cwd, env=self.env, capture_output=True, text=True, timeout=25)
        if fail:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(fail, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        base = Path(temp.name)
        self.env = dict(os.environ, GITHUB_ACTIONS='true', GITHUB_REPOSITORY='fixture/xdzip',
                        GITHUB_RUN_ID='123', GITHUB_RUN_ATTEMPT='1', RUNNER_ARCH='X64',
                        GITHUB_OUTPUT=str(base/'outputs'), GITHUB_WORKFLOW='Release')
        original = base/'producer'
        scripts = original/'scripts'
        scripts.mkdir(parents=True)
        for name in ('release_handoff.py', 'release_protocol.py', 'native_session_handoff.py',
                     'cli.py', 'desktop_environment.py', 'macos_arch.py', 'sync-version.py',
                     'build_identity.py', 'qt-license-sources.json'):
            shutil.copyfile(ROOT/'scripts'/name, scripts/name)
        shutil.copyfile(ROOT/'rust-toolchain.toml', original/'rust-toolchain.toml')
        (original/'VERSION.json').write_text('{"version":"1.2.3","build":9,"channel":"stable"}')
        (original/'.gitignore').write_text('/build/\n__pycache__/\n')
        self.command(original, 'git', 'init', '-q')
        self.command(original, 'git', 'add', '.')
        self.command(original, 'git', '-c', 'user.name=Fixture', '-c', 'user.email=test@example.invalid',
                     'commit', '-qm', 'Owned CLI fixture')
        self.revision = self.command(original, 'git', 'rev-parse', 'HEAD')
        self.consumer = base/'different workspace'
        self.command(base, 'git', 'clone', '--local', '-q', str(original), str(self.consumer))

        build = original/'build'
        for path in ['review/notices', 'review/runtime-notices', 'review/sbom-schemas', 'review/linux',
                     'desktop/cli/bin', 'desktop/cli/verification', 'desktop/apps/desktop',
                     'installer-tests/linux-packages', 'installer-tests/association-fixtures']:
            (build/path).mkdir(parents=True)
        (build/'review/package.json').write_text('{}')
        (build/'desktop/apps/desktop/m2-flat.zip').write_bytes(b'owned fixture')
        (build/'desktop/desktop-build.json').write_text(json.dumps(dict(
            status='passed', qt_sdk=dict(version='6.8.2', qmake_sha256='a'*64), cmake_cache_sha256='b'*64)))
        identity = dict(product='xdzip', component='cli', version='1.2.3', build=9, revision=self.revision[:12],
                        dirty=False, configuration='release', distribution='release', platform='linux',
                        architecture='x86_64')
        directory = build/'desktop/cli'
        (directory/'identity.json').write_text(json.dumps(identity))
        for name in ('xdzip', 'xdzip-launcher', 'xdzip-native-codec'):
            program = directory/'bin'/name
            program.write_text("#!/bin/sh\necho '" + json.dumps(identity) + "'\n")
            program.chmod(0o755)
        (directory/'verification/report.json').write_text(json.dumps(dict(
            status='passed', identity=identity, platform='linux',
            executable_sha256=cli.digest(directory/'bin/xdzip'), worker_sha256=cli.digest(directory/'bin/xdzip-native-codec'))))

        def fixture_notices(output):
            output.mkdir()
            for name in ('LICENSE', 'COPYRIGHT', 'rust-dependencies.json'):
                (output/name).write_text('owned fixture')

        with patch.object(cli, 'ROOT', original), patch.object(cli, 'notices', fixture_notices):
            cli.package(Namespace(build_dir=directory, output=build/'release-cli'), stage_only=True)
        self.command(original, sys.executable, 'scripts/release_handoff.py', 'pack')
        delivery = build/'release-handoff'
        current = json.loads((delivery/'receipt.json').read_bytes())
        session = build/'native-session-handoff'
        session.mkdir()
        archive = session/'native-session-input.tar.gz'
        archive.write_bytes(b'owned session fixture')
        handoff.write_receipt(session, {**current, 'archive_sha256': cli.digest(archive)})
        self.command(original, sys.executable, 'scripts/native_session_handoff.py', 'seal')
        outputs = dict(line.split('=', 1) for line in (base/'outputs').read_text().splitlines())
        self.env.update(GITHUB_RUN_ATTEMPT='2', XDZIP_HANDOFF_SHA256=outputs['package_receipt'])
        self.build = self.consumer/'build'
        self.work = self.build/'release-handoff'
        shutil.copytree(delivery, self.work)

    def invoke(self, operation, fail=None):
        return self.command(self.consumer, sys.executable, 'scripts/release_handoff.py', operation, fail=fail)

    def test_relocate_without_sdk_and_finish(self):
        self.invoke('unpack')
        self.assertFalse((self.build/'desktop/cli').exists())
        self.assertFalse((self.build/'desktop/CMakeCache.txt').exists())
        self.invoke('finish-cli')
        report = json.loads((self.build/'review/cli-package.json').read_bytes())
        self.assertEqual(report['source'], dict(commit=self.revision, dirty=False))
        archive = self.build/'review'/report['file']
        self.assertEqual(report['sha256'], cli.digest(archive))
        self.assertEqual(report['verification_sha256'], cli.digest(self.build/'release-cli/verification.json'))
        with tarfile.open(archive) as bundle:
            self.assertEqual(bundle.extractfile('bin/xdzip').read(),
                             (self.build/'release-cli/payload/bin/xdzip').read_bytes())

    def test_wrong_seal_attempt_run_architecture_or_content(self):
        file = self.work/'receipt.json'
        original = file.read_bytes()
        for key, value, error in [('XDZIP_HANDOFF_SHA256', '', 'receipt digest'),
                                  ('RUNNER_ARCH', 'ARM64', 'architecture'), ('GITHUB_RUN_ID', '456', 'different run')]:
            with patch.dict(self.env, {key: value}):
                self.invoke('unpack', error)
        forged = json.loads(original)
        forged['producer']['attempt'] = 3
        handoff.write_receipt(self.work, forged)
        self.invoke('unpack', 'receipt digest')
        with patch.dict(self.env, XDZIP_HANDOFF_SHA256=cli.digest(file)):
            self.invoke('unpack', 'attempt or toolchain')
        file.write_bytes(original)
        self.invoke('unpack')
        for path in ['payload/bin/xdzip', 'verification.json', 'payload/notices/LICENSE']:
            target = self.build/'release-cli'/path
            data = target.read_bytes()
            target.write_bytes(b'wrong')
            self.invoke('finish-cli', 'inputs changed')
            target.write_bytes(data)
        (self.build/'release-cli/payload/bin/xdzip-launcher').unlink()
        self.invoke('finish-cli', 'inputs changed')
        self.assertFalse((self.build/'review/cli-package.json').exists())


if __name__ == '__main__':
    unittest.main()
